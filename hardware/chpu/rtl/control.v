`timescale 1ns/1ps

module chpu_control (
    input      [5:0] opcode,
    input      [5:0] funct,
    output reg       reg_dst,
    output reg       alu_src,
    output reg       imm_zero_ext,
    output reg       mem_to_reg,
    output reg       reg_write,
    output reg       mem_read,
    output reg       mem_write,
    output reg       branch_eq,
    output reg       branch_ne,
    output reg       jump,
    output reg       jal,
    output reg       jr,
    output reg       uart_inst,
    output reg       halt_inst,
    output reg [3:0] alu_ctrl
);

    always @(*) begin
        reg_dst      = 1'b0;
        alu_src      = 1'b0;
        imm_zero_ext = 1'b0;
        mem_to_reg   = 1'b0;
        reg_write    = 1'b0;
        mem_read     = 1'b0;
        mem_write    = 1'b0;
        branch_eq    = 1'b0;
        branch_ne    = 1'b0;
        jump         = 1'b0;
        jal          = 1'b0;
        jr           = 1'b0;
        uart_inst    = 1'b0;
        halt_inst    = 1'b0;
        alu_ctrl     = 4'b0000;

        case (opcode)
            6'h00: begin
                case (funct)
                    6'h20: begin // SUMARL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0000;
                    end
                    6'h22: begin // RESTARL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0001;
                    end
                    6'h18: begin // MULTIRL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0110;
                    end
                    6'h1A: begin // DIVIRL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b1010;
                    end
                    6'h1B: begin // MODURL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b1011;
                    end
                    6'h24: begin // YRL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0010;
                    end
                    6'h25: begin // ORL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0011;
                    end
                    6'h26: begin // XORL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0100;
                    end
                    6'h2A: begin // MENORL
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0101;
                    end
                    6'h00: begin // DESPLIZQ / NOP
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b0111;
                    end
                    6'h02: begin // DESPLDER
                        reg_dst   = 1'b1;
                        reg_write = 1'b1;
                        alu_ctrl  = 4'b1000;
                    end
                    6'h08: begin // TALUEGOLUCAS
                        jr        = 1'b1;
                        reg_write = 1'b0;
                    end
                    default: begin
                    end
                endcase
            end

            6'h08: begin // SUMARLI
                alu_src   = 1'b1;
                reg_write = 1'b1;
                alu_ctrl  = 4'b0000;
            end
            6'h0A: begin // MENORLI
                alu_src   = 1'b1;
                reg_write = 1'b1;
                alu_ctrl  = 4'b0101;
            end
            6'h0C: begin // YRLI
                alu_src      = 1'b1;
                imm_zero_ext = 1'b1;
                reg_write    = 1'b1;
                alu_ctrl     = 4'b0010;
            end
            6'h0D: begin // ORLI
                alu_src      = 1'b1;
                imm_zero_ext = 1'b1;
                reg_write    = 1'b1;
                alu_ctrl     = 4'b0011;
            end
            6'h0F: begin // CARGAALTA
                alu_src      = 1'b1;
                imm_zero_ext = 1'b1;
                reg_write    = 1'b1;
                alu_ctrl     = 4'b1001;
            end
            6'h23: begin // CARGARL
                alu_src    = 1'b1;
                mem_read   = 1'b1;
                mem_to_reg = 1'b1;
                reg_write  = 1'b1;
                alu_ctrl   = 4'b0000;
            end
            6'h2B: begin // GUARDARL
                alu_src   = 1'b1;
                mem_write = 1'b1;
                alu_ctrl  = 4'b0000;
            end
            6'h04: begin // TEDACUEN
                branch_eq = 1'b1;
                alu_ctrl  = 4'b0001;
            end
            6'h05: begin // SINORL
                branch_ne = 1'b1;
                alu_ctrl  = 4'b0001;
            end
            6'h02: begin // SALTARL
                jump = 1'b1;
            end
            6'h03: begin // ALATAQUERL
                jump      = 1'b1;
                jal       = 1'b1;
                reg_write = 1'b1;
            end
            6'h3E: begin // JARL / JARLC
                uart_inst = 1'b1;
            end
            6'h3F: begin // QUIETORL
                halt_inst = 1'b1;
            end
            default: begin
            end
        endcase
    end

endmodule
