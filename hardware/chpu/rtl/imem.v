`timescale 1ns/1ps

module chpu_imem #(
    parameter DEPTH     = 65536,
    parameter INIT_FILE = ""
) (
    input  [31:0] addr,
    output [31:0] instr
);

    reg [31:0] mem [0:DEPTH-1];
    integer i;

    initial begin
        for (i = 0; i < DEPTH; i = i + 1) begin
            mem[i] = 32'h0000_0000;
        end
        if (INIT_FILE != "") begin
            $readmemh(INIT_FILE, mem);
        end
    end

    assign instr = mem[addr[17:2]];

endmodule
