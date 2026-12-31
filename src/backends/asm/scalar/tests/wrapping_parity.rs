use super::assert_owner_fixture_parity;

#[test]
fn explicit_wrapping_int_methods_match_in_c_and_asm_at_i64_boundaries() {
    assert_owner_fixture_parity(
        "fn main():\n    maximum = 9223372036854775807\n    minimum = maximum.wrapping_add(1)\n    print(minimum)\n    print(minimum.wrapping_neg())\n    print(maximum.wrapping_mul(2))\n    print(minimum.wrapping_sub(1))\n",
        b"-9223372036854775808\n-9223372036854775808\n-2\n9223372036854775807\n",
        "wrapping_int",
    );
}
