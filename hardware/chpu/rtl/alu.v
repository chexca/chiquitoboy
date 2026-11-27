`timescale 1ns/1ps

module chpu_alu (
    input      [31:0] a,
    input      [31:0] b,
    input      [4:0]  shamt,
    input      [3:0]  alu_ctrl,
    output reg [31:0] result,
    output            zero
);

    always @(*) begin
        case (alu_ctrl)
            4'b0000: result = a + b;
            4'b0001: result = a - b;
            4'b0010: result = a & b;
            4'b0011: result = a | b;
            4'b0100: result = a ^ b;
            4'b0101: result = ($signed(a) < $signed(b)) ? 32'd1 : 32'd0;
            4'b0110: result = a * b;
            4'b0111: result = b << shamt;
            4'b1000: result = b >> shamt;
            4'b1001: result = {b[15:0], 16'h0000};
            4'b1010: result = (b != 32'd0) ? ($signed(a) / $signed(b)) : 32'sd0;
            4'b1011: result = (b != 32'd0) ? ($signed(a) % $signed(b)) : 32'sd0;
            default: result = 32'd0;
        endcase
    end

    assign zero = (result == 32'd0);

endmodule
