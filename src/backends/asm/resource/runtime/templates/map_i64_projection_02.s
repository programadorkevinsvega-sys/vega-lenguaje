.type lg_list_i64_at, @function
lg_list_i64_at:
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    testq %rsi, %rsi
    js .Lvega_map_runtime_failure
    cmpq 16(%rdi), %rsi
    jae .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 8(%rdi), %rdx
    testq %rdx, %rdx
    je .Lvega_map_runtime_failure
    cmpq $0, (%rdx,%rsi,8)
    je .Lvega_map_runtime_failure
    movq (%rax,%rsi,8), %rax
    ret
.size lg_list_i64_at, .-lg_list_i64_at

.type lg_list_i64_clear, @function
lg_list_i64_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -16(%rbp)
    je .Lvega_list_i64_clear_done
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.Lvega_list_i64_clear_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .Lvega_list_i64_clear_done
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    movq -24(%rbp), %rcx
    movq $0, (%rcx,%rax,8)
    incq -40(%rbp)
    jmp .Lvega_list_i64_clear_loop
.Lvega_list_i64_clear_done:
    movq -8(%rbp), %rax
    movq $0, 16(%rax)
    leave
    ret
.size lg_list_i64_clear, .-lg_list_i64_clear

.type lg_list_i64_pop, @function
lg_list_i64_pop:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    testq %rax, %rax
    je .Lvega_list_i64_pop_none
    decq %rax
    movq %rax, -24(%rbp)
    movq 0(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movq 8(%rdi), %rdx
    testq %rdx, %rdx
    je .Lvega_map_runtime_failure
    movq (%rcx,%rax,8), %r8
    movq %r8, -32(%rbp)
    leaq (%rdx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -8(%rbp), %rcx
    movq -24(%rbp), %rax
    movq 0(%rcx), %rdx
    movq $0, (%rdx,%rax,8)
    movq %rax, 16(%rcx)
    movq -16(%rbp), %rdx
    movq $1, 0(%rdx)
    movq -32(%rbp), %rax
    movq %rax, 8(%rdx)
    leave
    ret
.Lvega_list_i64_pop_none:
    movq -16(%rbp), %rdx
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    leave
    ret
.size lg_list_i64_pop, .-lg_list_i64_pop

.type lg_list_i64_drop, @function
lg_list_i64_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 24(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -48(%rbp)
    jne .Lvega_list_drop_has_capacity
    cmpq $0, -16(%rbp)
    jne .Lvega_map_runtime_failure
    cmpq $0, -24(%rbp)
    jne .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_list_drop_release
.Lvega_list_drop_has_capacity:
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.Lvega_list_drop_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .Lvega_list_drop_release
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    movq -24(%rbp), %rcx
    movq $0, (%rcx,%rax,8)
    incq -40(%rbp)
    jmp .Lvega_list_drop_loop
.Lvega_list_drop_release:
    movq -24(%rbp), %rdi
    testq %rdi, %rdi
    je .Lvega_list_drop_free_ids
    call free@PLT
.Lvega_list_drop_free_ids:
    movq -32(%rbp), %rdi
    testq %rdi, %rdi
    je .Lvega_list_drop_clear
    call free@PLT
.Lvega_list_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    leave
    ret
.size lg_list_i64_drop, .-lg_list_i64_drop
