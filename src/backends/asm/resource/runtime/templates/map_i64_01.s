
.pushsection .data
.balign 8
.Lvega_map_next_id:
    .quad 1
.popsection
.pushsection .bss
.balign 8
.Lvega_map_ids_created:
    .quad 0
.Lvega_map_ids_retired:
    .quad 0
.popsection

.type lg_map_i64_next_id, @function
lg_map_i64_next_id:
    movq $1, %rax
    lock xaddq %rax, .Lvega_map_next_id(%rip)
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    lock incq .Lvega_map_ids_created(%rip)
    ret
.size lg_map_i64_next_id, .-lg_map_i64_next_id

.type lg_map_i64_retire_id, @function
lg_map_i64_retire_id:
    movq (%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq $0, (%rdi)
    lock incq .Lvega_map_ids_retired(%rip)
    ret
.size lg_map_i64_retire_id, .-lg_map_i64_retire_id

.type lg_map_i64_verify_ids, @function
lg_map_i64_verify_ids:
    movq .Lvega_map_ids_created(%rip), %rax
    cmpq .Lvega_map_ids_retired(%rip), %rax
    jne .Lvega_map_ids_mismatch
    xorl %eax, %eax
    ret
.size lg_map_i64_verify_ids, .-lg_map_i64_verify_ids

.type lg_map_i64_init, @function
lg_map_i64_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $0, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $8, %rax
.Lvega_map_init_capacity:
    cmpq -16(%rbp), %rax
    jae .Lvega_map_init_allocate
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    jmp .Lvega_map_init_capacity
.Lvega_map_init_allocate:
    movabsq $0x0555555555555555, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq %rax, %rdi
    movq $48, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -56(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq $0, 8(%r10)
    movq -48(%rbp), %rax
    movq %rax, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    movq %rax, 40(%r10)
    movq -56(%rbp), %rax
    movq %rax, 48(%r10)
    movq $0, 64(%r10)
    leaq 24(%r10), %rdi
    movq $8, %rsi
    xorl %edx, %edx
    call getrandom@PLT
    cmpq $8, %rax
    jne .Lvega_map_init_random_failure
    movq -8(%rbp), %r10
    movq $1, 56(%r10)
    leave
    ret
.Lvega_map_init_random_failure:
    movq -56(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size lg_map_i64_init, .-lg_map_i64_init

.type lg_map_i64_find, @function
lg_map_i64_find:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 24(%rdi), %rax
    xorq -16(%rbp), %rax
    movq %rax, %rdx
    shrq $30, %rdx
    xorq %rdx, %rax
    movabsq $0xbf58476d1ce4e5b9, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $27, %rdx
    xorq %rdx, %rax
    movabsq $0x94d049bb133111eb, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $31, %rdx
    xorq %rdx, %rax
    movq -24(%rbp), %rcx
    decq %rcx
    andq %rcx, %rax
    movq %rax, -32(%rbp)
    movq $0, -40(%rbp)
    movq $0, -48(%rbp)
    movq $0, -56(%rbp)
.Lvega_map_find_loop:
    movq -32(%rbp), %rax
    leaq (%rax,%rax,2), %rcx
    shlq $4, %rcx
    addq 0(%rdi), %rcx
    movq %rcx, -56(%rbp)
    movq 0(%rcx), %rdx
    cmpq $0, %rdx
    je .Lvega_map_find_empty
    cmpq $2, %rdx
    je .Lvega_map_find_tombstone
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq 8(%rcx), %rdx
    cmpq -16(%rbp), %rdx
    je .Lvega_map_find_found
    jmp .Lvega_map_find_next
.Lvega_map_find_empty:
    movq -48(%rbp), %rax
    testq %rax, %rax
    cmovneq %rax, %rcx
    movq %rcx, %rax
    xorl %edx, %edx
    leave
    ret
.Lvega_map_find_tombstone:
    cmpq $0, -48(%rbp)
    jne .Lvega_map_find_next
    movq -56(%rbp), %rax
    movq %rax, -48(%rbp)
.Lvega_map_find_next:
    incq -40(%rbp)
    movq -40(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .Lvega_map_find_exhausted
    incq -32(%rbp)
    movq -24(%rbp), %rax
    decq %rax
    andq %rax, -32(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_find_loop
.Lvega_map_find_found:
    movq -56(%rbp), %rax
    movq $1, %rdx
    leave
    ret
.Lvega_map_find_exhausted:
    movq -48(%rbp), %rax
    xorl %edx, %edx
    leave
    ret
.size lg_map_i64_find, .-lg_map_i64_find

.type lg_map_i64_set, @function
lg_map_i64_set:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
.Lvega_map_set_find:
    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_set_grow
    movq %rax, -32(%rbp)
    cmpq $1, %rdx
    je .Lvega_map_set_update
    movq -8(%rbp), %rcx
    cmpq $-1, 64(%rcx)
    je .Lvega_map_runtime_failure
    movq -32(%rbp), %rax
    movq $1, 0(%rax)
    movq -16(%rbp), %rcx
    movq %rcx, 8(%rax)
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rax)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 24(%rcx)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -8(%rbp), %rcx
    movq 64(%rcx), %rdx
    movq -32(%rbp), %rcx
    movq %rdx, 40(%rcx)
    movq -8(%rbp), %rcx
    incq 64(%rcx)
    movq -8(%rbp), %rcx
    incq 8(%rcx)
    leave
    ret
.Lvega_map_set_update:
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -32(%rbp), %rdx
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rdx)
    leave
    ret
.Lvega_map_set_grow:
    movq -8(%rbp), %rdi
    call lg_map_i64_resize
    jmp .Lvega_map_set_find
.size lg_map_i64_set, .-lg_map_i64_set

