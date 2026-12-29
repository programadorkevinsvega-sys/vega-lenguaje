    (void)ssa_10;
    (void)ssa_11;
    (void)ssa_12;
    (void)ssa_13;
    (void)ssa_14;
    (void)ssa_16;
    (void)ssa_18;
    (void)ssa_19;
    (void)ssa_20;
    (void)ssa_21;
    (void)ssa_22;
    (void)ssa_24;
    (void)ssa_26;
    (void)ssa_27;
    (void)ssa_28;
    (void)ssa_29;
    (void)ssa_30;
    (void)ssa_32;
    (void)ssa_34;
    (void)ssa_35;
    (void)ssa_36;
    (void)ssa_37;
    (void)ssa_38;
    (void)ssa_39;
    (void)ssa_40;
    (void)ssa_41;
    (void)ssa_42;
    (void)ssa_43;
    (void)ssa_44;
    (void)ssa_45;
    (void)ssa_46;
    (void)ssa_47;
    (void)ssa_48;
    (void)ssa_49;
    (void)ssa_50;
    (void)ssa_51;
    (void)ssa_52;
    (void)ssa_54;
    (void)ssa_56;
    (void)ssa_57;
    (void)ssa_58;
    (void)ssa_59;
    (void)ssa_60;
    (void)ssa_62;
    (void)ssa_64;
    (void)ssa_65;
    (void)ssa_66;
    (void)ssa_67;
    (void)ssa_68;
    (void)ssa_70;
    (void)ssa_72;
    (void)ssa_73;
    (void)ssa_74;
    (void)ssa_75;
    (void)ssa_76;
    (void)ssa_77;
    (void)ssa_78;
    (void)ssa_80;
    (void)ssa_82;
    (void)ssa_83;
    (void)ssa_84;
    (void)ssa_85;
    (void)ssa_90;
    (void)ssa_91;
    (void)ssa_92;
    (void)ssa_94;
    (void)ssa_95;
    (void)ssa_96;
    (void)ssa_97;
    (void)ssa_98;
    (void)ssa_99;
    (void)ssa_100;
    (void)ssa_101;
    (void)ssa_102;
    (void)ssa_103;
    (void)ssa_105;
    (void)ssa_108;
    (void)ssa_109;
    (void)ssa_110;
    (void)ssa_111;
    (void)ssa_112;
    (void)ssa_113;
    (void)ssa_114;
    (void)ssa_115;
    (void)ssa_117;
    (void)ssa_119;
    (void)ssa_120;
    (void)ssa_121;
    (void)ssa_122;
    (void)ssa_123;
    (void)ssa_124;
    (void)ssa_125;
    (void)ssa_127;
    (void)ssa_131;
    (void)ssa_134;
    (void)ssa_135;
    (void)ssa_136;
    (void)ssa_137;
    (void)ssa_138;
    (void)ssa_139;
    (void)ssa_140;
    (void)ssa_141;
    (void)ssa_143;
    (void)ssa_145;
    (void)ssa_146;
    (void)ssa_147;
    (void)ssa_148;
    (void)ssa_149;
}

int64_t vega_identidad__Int(int64_t local_0) {
    int64_t ssa_0 = 0;
    goto vega_block_0;
vega_block_0: ;
    ssa_0 = local_0;
    return ssa_0;
    (void)local_0;
    (void)ssa_0;
}

lg_owned_str vega_identidad__Str(lg_owned_str local_0) {
    lg_owned_str ssa_0 = {0};
    goto vega_block_0;
vega_block_0: ;
    if (!local_0.active) lg_panic("Resource SSA MoveOwner en identidad__Str: slot local_0 inactivo");
    ssa_0 = lg_owned_str_move(&local_0);
    return lg_owned_str_move(&ssa_0);
    (void)local_0;
    (void)ssa_0;
}


/* Canonical verified Vega OwnerId manifest; generated from Resource SSA. */
struct vega_owner_identity { unsigned int function; unsigned int index; unsigned int kind; };
const struct vega_owner_identity vega_owner_identity_manifest[] = {
    {0u, 0u, 1u},
    {0u, 1u, 1u},
    {0u, 2u, 1u},
    {0u, 3u, 1u},
    {0u, 4u, 1u},
    {0u, 5u, 1u},
    {0u, 6u, 1u},
    {0u, 7u, 1u},
    {0u, 8u, 1u},
    {0u, 9u, 1u},
    {0u, 10u, 1u},
    {0u, 11u, 1u},
    {0u, 12u, 1u},
    {0u, 13u, 1u},
    {0u, 14u, 1u},
    {0u, 15u, 1u},
    {0u, 16u, 1u},
    {0u, 17u, 1u},
    {0u, 18u, 1u},
    {0u, 19u, 1u},
    {0u, 20u, 1u},
    {0u, 21u, 1u},
    {0u, 22u, 1u},
    {0u, 23u, 1u},
    {0u, 24u, 1u},
    {0u, 25u, 1u},
    {0u, 26u, 1u},
    {0u, 27u, 1u},
    {0u, 28u, 1u},
    {0u, 29u, 1u},
    {0u, 30u, 1u},
    {0u, 31u, 1u},
    {0u, 32u, 1u},
    {0u, 33u, 1u},
    {0u, 34u, 1u},
    {0u, 35u, 1u},
    {0u, 36u, 1u},
    {0u, 37u, 1u},
    {0u, 38u, 1u},
    {0u, 0u, 4u},
    {0u, 1u, 4u},
    {0u, 2u, 4u},
    {0u, 3u, 4u},
    {0u, 4u, 4u},
    {0u, 5u, 4u},
    {0u, 6u, 4u},
    {0u, 7u, 4u},
    {0u, 8u, 4u},
    {0u, 9u, 4u},
    {0u, 10u, 4u},
    {0u, 11u, 4u},
    {0u, 12u, 4u},
    {0u, 13u, 4u},
    {0u, 14u, 4u},
    {0u, 15u, 4u},
    {0u, 16u, 4u},
    {0u, 17u, 4u},
    {0u, 18u, 4u},
    {0u, 19u, 4u},
    {0u, 20u, 4u},
    {0u, 21u, 4u},
    {0u, 22u, 4u},
    {0u, 23u, 4u},
    {0u, 24u, 4u},
    {0u, 25u, 4u},
    {0u, 26u, 4u},
    {0u, 27u, 4u},
    {0u, 28u, 4u},
    {0u, 29u, 4u},
    {0u, 30u, 4u},
    {0u, 31u, 4u},
    {0u, 32u, 4u},
    {0u, 33u, 4u},
    {0u, 34u, 4u},
    {0u, 35u, 4u},
    {0u, 36u, 4u},
    {0u, 37u, 4u},
    {0u, 38u, 4u},
    {0u, 39u, 4u},
    {0u, 40u, 4u},
    {0u, 41u, 4u},
    {0u, 42u, 4u},
    {0u, 43u, 4u},
    {2u, 0u, 0u},
};
