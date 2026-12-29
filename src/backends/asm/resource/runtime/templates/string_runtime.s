
.type lg_string_drop, @function
lg_string_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 48(%rdi)
    jne .Lvega_string_invalid_owner
    cmpq $0, 16(%rdi)
    je .Lvega_string_drop_clear
    cmpq $1, 16(%rdi)
    jne .Lvega_string_invalid_owner
    movq 0(%rdi), %rdi
    testq %rdi, %rdi
    je .Lvega_string_invalid_owner
    call free@PLT
.Lvega_string_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    leave
    ret
.size lg_string_drop, .-lg_string_drop

.type lg_string_clone, @function
lg_string_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 48(%rdi)
    jne .Lvega_string_invalid_owner
    movq 8(%rdi), %rax
    testq %rax, %rax
    js .Lvega_string_invalid_owner
    movq %rax, -48(%rbp)
    movq 16(%rdi), %rax
    cmpq $1, %rax
    ja .Lvega_string_invalid_owner
    movq %rax, -56(%rbp)
    movq -8(%rbp), %rsi
    movq -16(%rbp), %rdi
    movq $7, %rcx
    rep movsq
    movq -16(%rbp), %r10
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    cmpq $0, -56(%rbp)
    je .Lvega_string_clone_done
    movq -48(%rbp), %rax
    movabsq $0x7ffffffffffffffe, %rcx
    cmpq %rcx, %rax
    ja .Lvega_string_runtime_failure
    leaq 1(%rax), %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movq %rax, -64(%rbp)
    movq -8(%rbp), %rsi
    movq 0(%rsi), %rsi
    movq -64(%rbp), %rdi
    movq -48(%rbp), %rcx
    rep movsb
    movq $0, (%rdi)
    movq -16(%rbp), %r10
    movq -64(%rbp), %rax
    movq %rax, 0(%r10)
    movq $1, 16(%r10)
.Lvega_string_clone_done:
    leave
    ret
.size lg_string_clone, .-lg_string_clone

.type lg_string_from_i64, @function
lg_string_from_i64:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    leaq -72(%rbp), %rdi
    movq $64, %rsi
    leaq .Lvega_fmt_i64_raw(%rip), %rdx
    movq -16(%rbp), %rcx
    xorl %eax, %eax
    call snprintf@PLT
    testl %eax, %eax
    js .Lvega_string_runtime_failure
    movq %rax, -48(%rbp)
    leaq 1(%rax), %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movq %rax, -56(%rbp)
    movq %rax, %rdi
    leaq -72(%rbp), %rsi
    movq -48(%rbp), %rdx
    incq %rdx
    call memcpy@PLT
    movq -8(%rbp), %r10
    movq -56(%rbp), %rax
    movq %rax, 0(%r10)
    movq -48(%rbp), %rax
    movq %rax, 8(%r10)
    movq $1, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    leave
    ret
.size lg_string_from_i64, .-lg_string_from_i64

.type lg_string_from_bool, @function
lg_string_from_bool:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    testq %rsi, %rsi
    je .Lvega_string_from_bool_false
    movq $5, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movl $0x65757274, (%rax)
    movb $0, 4(%rax)
    movq $4, %rcx
    jmp .Lvega_string_from_bool_finish
.Lvega_string_from_bool_false:
    movq $6, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movl $0x736c6166, (%rax)
    movw $0x0065, 4(%rax)
    movq $5, %rcx
.Lvega_string_from_bool_finish:
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq %rcx, 8(%r10)
    movq $1, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    leave
    ret
.size lg_string_from_bool, .-lg_string_from_bool
