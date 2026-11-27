`timescale 1ns/1ps

module chpu_tb;

    reg         clk;
    reg         rst;
    wire        halted;
    wire        uart_valid;
    wire        uart_mode;
    wire [31:0] uart_data;
    wire [31:0] dbg_pc;

    reg [4095:0] hex_file;
    reg [4095:0] vcd_file;
    integer      max_cycles;
    integer      cycles;
    reg          quiet;

    chpu_top dut (
        .clk(clk),
        .rst(rst),
        .halted(halted),
        .uart_valid(uart_valid),
        .uart_mode(uart_mode),
        .uart_data(uart_data),
        .dbg_pc(dbg_pc)
    );

    always #5 clk = ~clk;

    initial begin
        clk    = 1'b0;
        rst    = 1'b1;
        cycles = 0;

        hex_file = "program.hex";
        if (!$value$plusargs("HEX=%s", hex_file)) begin
            // Default program.hex
        end

        vcd_file = "chpu_wave.vcd";
        if (!$value$plusargs("VCD=%s", vcd_file)) begin
            // Default chpu_wave.vcd
        end

        max_cycles = 200000;
        if (!$value$plusargs("MAX_CYCLES=%d", max_cycles)) begin
            // Default 200000
        end

        quiet = $test$plusargs("QUIET");

        $dumpfile(vcd_file);
        $dumpvars(0, chpu_tb);

        // Wait 1ns so u_imem initial clear finishes before loading HEX
        #1;
        $readmemh(hex_file, dut.u_imem.mem);

        if (!quiet) begin
            $display("[ChPU] Cargando programa desde: %0s", hex_file);
            $display("[ChPU] VCD: %0s | MAX_CYCLES: %0d", vcd_file, max_cycles);
        end

        repeat (2) @(posedge clk);
        @(negedge clk);
        rst = 1'b0;
    end

    always @(posedge clk) begin
        if (!rst) begin
            if (uart_valid) begin
                if (uart_mode == 1'b0) begin
                    $display("%0d", $signed(uart_data));
                end else begin
                    $write("%c", uart_data[7:0]);
                end
            end

            if (halted) begin
                if (!quiet) begin
                    $display("[ChPU] HALTED tras %0d ciclos (PC=0x%08h)", cycles, dbg_pc);
                end
                $finish;
            end else begin
                cycles = cycles + 1;
                if (cycles >= max_cycles) begin
                    $display("[ChPU] ERROR: Timeout tras %0d ciclos (PC=0x%08h)", cycles, dbg_pc);
                    $fatal(1, "Timeout alcanzado");
                end
            end
        end
    end

endmodule
