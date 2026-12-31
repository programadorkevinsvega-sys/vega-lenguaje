.type lg_map_i64_at, @function
lg_map_i64_at:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    leaq 16(%rax), %rax
    leave
    ret
.size lg_map_i64_at, .-lg_map_i64_at
