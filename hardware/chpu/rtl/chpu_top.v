`timescale 1ns/1ps

module chpu_top #(
    parameter        IMEM_FILE  = "",
    parameter        IMEM_DEPTH = 65536,
    parameter        DMEM_DEPTH = 65536,
    parameter [31:0] SP_INIT    = 32'h0003_FFFC
) (
    input             clk,
    input             rst,
    output reg        halted,
    output reg        uart_valid,
    output reg        uart_mode,
    output reg [31:0] uart_data,
    output     [31:0] dbg_pc
);

    reg [31:0] pc;
    assign dbg_pc = pc;

    // Instruction Fetch
    wire [31:0] instr;

    chpu_imem #(
        .DEPTH(IMEM_DEPTH),
        .INIT_FILE(IMEM_FILE)
    ) u_imem (
        .addr(pc),
        .instr(instr)
    );

    // Instruction Decode
    wire [5:0]  opcode = instr[31:26];
    wire [4:0]  rs_idx = instr[25:21];
    wire [4:0]  rt_idx = instr[20:16];
    wire [4:0]  rd_idx = instr[15:11];
    wire [4:0]  shamt  = instr[10:6];
    wire [5:0]  funct  = instr[5:0];
    wire [15:0] imm16  = instr[15:0];

    // Control Signals
    wire       reg_dst;
    wire       alu_src;
    wire       imm_zero_ext;
    wire       mem_to_reg;
    wire       reg_write;
    wire       mem_read;
    wire       mem_write;
    wire       branch_eq;
    wire       branch_ne;
    wire       jump;
    wire       jal;
    wire       jr;
    wire       uart_inst;
    wire       halt_inst;
    wire [3:0] alu_ctrl;

    chpu_control u_control (
        .opcode(opcode),
        .funct(funct),
        .reg_dst(reg_dst),
        .alu_src(alu_src),
        .imm_zero_ext(imm_zero_ext),
        .mem_to_reg(mem_to_reg),
        .reg_write(reg_write),
        .mem_read(mem_read),
        .mem_write(mem_write),
        .branch_eq(branch_eq),
        .branch_ne(branch_ne),
        .jump(jump),
        .jal(jal),
        .jr(jr),
        .uart_inst(uart_inst),
        .halt_inst(halt_inst),
        .alu_ctrl(alu_ctrl)
    );

    // Immediate Extension
    wire [31:0] imm_sext = {{16{imm16[15]}}, imm16};
    wire [31:0] imm_zext = {16'h0000, imm16};
    wire [31:0] imm_ext  = imm_zero_ext ? imm_zext : imm_sext;

    // Register File
    wire [31:0] rd1;
    wire [31:0] rd2;
    wire [4:0]  rf_wa;
    wire [31:0] rf_wd;
    wire        rf_we;
    wire [31:0] alu_result;
    wire [31:0] dmem_rd;
    wire [31:0] pc_plus4;

    assign rf_wa = jal ? 5'd31 : (reg_dst ? rd_idx : rt_idx);
    assign rf_wd = jal ? pc_plus4 : (mem_to_reg ? dmem_rd : alu_result);
    assign rf_we = reg_write && !halted;

    chpu_regfile #(
        .SP_INIT(SP_INIT)
    ) u_regfile (
        .clk(clk),
        .rst(rst),
        .we(rf_we),
        .ra1(rs_idx),
        .ra2(rt_idx),
        .wa(rf_wa),
        .wd(rf_wd),
        .rd1(rd1),
        .rd2(rd2)
    );

    // ALU
    wire [31:0] alu_b = alu_src ? imm_ext : rd2;
    wire        alu_zero;

    chpu_alu u_alu (
        .a(rd1),
        .b(alu_b),
        .shamt(shamt),
        .alu_ctrl(alu_ctrl),
        .result(alu_result),
        .zero(alu_zero)
    );

    // MMIO UART Detection & Data Memory
    wire is_mmio_char = mem_write && (alu_result == 32'hFFFF_0000);
    wire is_mmio_int  = mem_write && (alu_result == 32'hFFFF_0004);
    wire is_mmio      = is_mmio_char || is_mmio_int;
    wire is_dmem_addr = (alu_result[31:18] == 14'd0);
    wire dmem_we      = mem_write && is_dmem_addr && !is_mmio && !halted;

    chpu_dmem #(
        .DEPTH(DMEM_DEPTH)
    ) u_dmem (
        .clk(clk),
        .we(dmem_we),
        .addr(alu_result),
        .wd(rd2),
        .rd(dmem_rd)
    );

    // Next PC Calculation
    wire [31:0] branch_target;
    wire [31:0] jump_target;
    wire        take_branch;
    wire [31:0] pc_next;

    assign pc_plus4      = pc + 32'd4;
    assign branch_target = pc_plus4 + {imm_sext[29:0], 2'b00};
    assign jump_target   = {pc_plus4[31:28], instr[25:0], 2'b00};
    assign take_branch   = (branch_eq && alu_zero) || (branch_ne && !alu_zero);
    assign pc_next       = jr          ? rd1 :
                           jump        ? jump_target :
                           take_branch ? branch_target :
                                         pc_plus4;

    // Sequential State Update
    always @(posedge clk) begin
        if (rst) begin
            pc         <= 32'd0;
            halted     <= 1'b0;
            uart_valid <= 1'b0;
            uart_mode  <= 1'b0;
            uart_data  <= 32'd0;
        end else if (!halted) begin
            if (halt_inst) begin
                halted     <= 1'b1;
                uart_valid <= 1'b0;
            end else begin
                pc <= pc_next;
                if (uart_inst) begin
                    uart_valid <= 1'b1;
                    uart_mode  <= imm16[0];
                    uart_data  <= rd1;
                end else if (is_mmio_char) begin
                    uart_valid <= 1'b1;
                    uart_mode  <= 1'b1;
                    uart_data  <= rd2;
                end else if (is_mmio_int) begin
                    uart_valid <= 1'b1;
                    uart_mode  <= 1'b0;
                    uart_data  <= rd2;
                end else begin
                    uart_valid <= 1'b0;
                end
            end
        end else begin
            uart_valid <= 1'b0;
        end
    end

endmodule
