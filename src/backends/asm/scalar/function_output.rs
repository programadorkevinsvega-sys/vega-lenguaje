pub(super) fn append_function(output: &mut String, symbol: &str, body: &str) {
    output.push_str(&format!(
        "\n.globl {symbol}\n.type {symbol}, @function\n{symbol}:\n"
    ));
    output.push_str(body);
    output.push_str(&format!(".size {symbol}, .-{symbol}\n"));
}
