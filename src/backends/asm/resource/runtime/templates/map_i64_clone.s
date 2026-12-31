.type lg_map_i64_clone, @function
lg_map_i64_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rsi
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call lg_map_i64_init
    movq -8(%rbp), %r10
    movq 24(%r10), %rax
    movq -16(%rbp), %r10
    movq %rax, 24(%r10)
    movq $0, -48(%rbp)
.Lvega_map_i64_clone_loop:
    movq -48(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .Lvega_map_i64_clone_done
    leaq (%rax,%rax,2), %rcx
    shlq $4, %rcx
    addq 0(%r10), %rcx
    movq %rcx, -56(%rbp)
    cmpq $1, 0(%rcx)
    jne .Lvega_map_i64_clone_next
    movq -16(%rbp), %rdi
    movq 8(%rcx), %rsi
    movq 16(%rcx), %rdx
    call lg_map_i64_set
    movq -56(%rbp), %r10
    movq 8(%r10), %rsi
    movq -16(%rbp), %rdi
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq %rax, -64(%rbp)
    movq -56(%rbp), %r10
    movq 40(%r10), %rax
    movq -64(%rbp), %r10
    movq %rax, 40(%r10)
.Lvega_map_i64_clone_next:
    incq -48(%rbp)
    jmp .Lvega_map_i64_clone_loop
.Lvega_map_i64_clone_done:
    movq -8(%rbp), %r10
    movq 64(%r10), %rax
    movq -16(%rbp), %r10
    movq %rax, 64(%r10)
    leave
    ret
.size lg_map_i64_clone, .-lg_map_i64_clone
