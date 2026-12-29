.type lg_map_i64_resize, @function
lg_map_i64_resize:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -16(%rbp)
    movq 16(%rdi), %rax
    movabsq $0x02aaaaaaaaaaaaaa, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    shlq $1, %rax
    movq %rax, -24(%rbp)
    movq %rax, %rdi
    movq $48, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -24(%rbp), %rax
    movq %rax, 16(%r10)
    movq $0, 8(%r10)
    movq $0, -48(%rbp)
.Lvega_map_resize_loop:
    movq -48(%rbp), %rax
    cmpq -40(%rbp), %rax
    jge .Lvega_map_resize_done
    movq -48(%rbp), %rax
    leaq (%rax,%rax,2), %rcx
    shlq $4, %rcx
    addq -16(%rbp), %rcx
    movq %rcx, -56(%rbp)
    cmpq $1, 0(%rcx)
    jne .Lvega_map_resize_next
    movq 8(%rcx), %rsi
    movq -8(%rbp), %rdi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -64(%rbp)
    movq -56(%rbp), %rcx
    movq -64(%rbp), %rdx
    movq 0(%rcx), %rax
    movq %rax, 0(%rdx)
    movq 8(%rcx), %rax
    movq %rax, 8(%rdx)
    movq 16(%rcx), %rax
    movq %rax, 16(%rdx)
    movq 24(%rcx), %rax
    movq %rax, 24(%rdx)
    movq 32(%rcx), %rax
    movq %rax, 32(%rdx)
    movq 40(%rcx), %rax
    movq %rax, 40(%rdx)
    movq -8(%rbp), %rax
    incq 8(%rax)
.Lvega_map_resize_next:
    incq -48(%rbp)
    jmp .Lvega_map_resize_loop
.Lvega_map_resize_done:
    movq -16(%rbp), %rdi
    call free@PLT
    leave
    ret
.size lg_map_i64_resize, .-lg_map_i64_resize

.type lg_map_i64_get, @function
lg_map_i64_get:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_get_done
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
.Lvega_map_get_done:
    leave
    ret
.size lg_map_i64_get, .-lg_map_i64_get

.type lg_map_i64_contains, @function
lg_map_i64_contains:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call lg_map_i64_find
    movq %rdx, %rax
    leave
    ret
.size lg_map_i64_contains, .-lg_map_i64_contains

.type lg_map_i64_remove, @function
lg_map_i64_remove:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_remove_done
    movq %rax, -32(%rbp)
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq -32(%rbp), %rax
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    movq $2, 0(%rax)
    movq $0, 8(%rax)
    movq $0, 16(%rax)
    movq $0, 24(%rax)
    movq $0, 32(%rax)
    movq $0, 40(%rax)
    movq -8(%rbp), %rcx
    decq 8(%rcx)
.Lvega_map_remove_done:
    leave
    ret
.size lg_map_i64_remove, .-lg_map_i64_remove

.type lg_map_i64_clear, @function
lg_map_i64_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $0, -16(%rbp)
.Lvega_map_clear_loop:
    movq -16(%rbp), %rax
    movq -8(%rbp), %rcx
    cmpq 16(%rcx), %rax
    jae .Lvega_map_clear_done
    leaq (%rax,%rax,2), %rdx
    shlq $4, %rdx
    movq -8(%rbp), %rcx
    addq 0(%rcx), %rdx
    movq %rdx, -24(%rbp)
    cmpq $1, 0(%rdx)
    je .Lvega_map_clear_live
    cmpq $0, 0(%rdx)
    je .Lvega_map_clear_reset
    cmpq $2, 0(%rdx)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_map_clear_reset
.Lvega_map_clear_live:
    movq -24(%rbp), %rax
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -24(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
.Lvega_map_clear_reset:
    movq -24(%rbp), %rcx
    movq $0, 0(%rcx)
    movq $0, 8(%rcx)
    movq $0, 16(%rcx)
    movq $0, 24(%rcx)
    movq $0, 32(%rcx)
    movq $0, 40(%rcx)
    incq -16(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_clear_loop
.Lvega_map_clear_done:
    movq $0, 8(%rdi)
    movq $0, 64(%rdi)
    leave
    ret
.size lg_map_i64_clear, .-lg_map_i64_clear

.type lg_map_i64_drop, @function
lg_map_i64_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    call lg_map_i64_clear
    movq -8(%rbp), %rax
    movq 0(%rax), %rdi
    testq %rdi, %rdi
    je .Lvega_map_drop_clear
    call free@PLT
.Lvega_map_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    movq $0, 64(%rdi)
    leave
    ret
.size lg_map_i64_drop, .-lg_map_i64_drop
