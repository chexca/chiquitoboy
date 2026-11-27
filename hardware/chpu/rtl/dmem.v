`timescale 1ns/1ps

module chpu_dmem #(
    parameter DEPTH = 65536
) (
    input         clk,
    input         we,
    input  [31:0] addr,
    input  [31:0] wd,
    output [31:0] rd
);

    reg [31:0] mem [0:DEPTH-1];
    integer i;

    initial begin
        for (i = 0; i < DEPTH; i = i + 1) begin
            mem[i] = 32'd0;
        end
    end

    assign rd = mem[addr[17:2]];

    always @(posedge clk) begin
        if (we) begin
            mem[addr[17:2]] <= wd;
        end
    end

endmodule
