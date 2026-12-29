
.type lg_map_i64_project, @function
lg_map_i64_project:
    pushq %rbp
    movq %rsp, %rbp
    subq $112, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    cmpq $0, 56(%rsi)
    jne .Lvega_map_runtime_failure
    movq 8(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -56(%rbp)
    movq 16(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movabsq $0x1fffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, 16(%rsi)
    movq %rax, 24(%rsi)
    movq -24(%rbp), %rax
    movq %rax, 32(%rsi)
    movq -32(%rbp), %rax
    movq %rax, 40(%rsi)
    movq -40(%rbp), %rax
    movq %rax, 48(%rsi)
    movq -56(%rbp), %rax
    testq %rax, %rax
    je .Lvega_map_project_empty
    movq %rax, %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -16(%rbp), %rcx
    movq %rax, 0(%rcx)
    movq -56(%rbp), %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_project_alloc_ids_failed
    movq -16(%rbp), %rcx
    movq %rax, 8(%rcx)
    movq $0, -64(%rbp)
    movq $0, -72(%rbp)
    movq $0, -104(%rbp)
.Lvega_map_project_next:
    movq -64(%rbp), %rax
    cmpq -56(%rbp), %rax
    jae .Lvega_map_project_done
    movq $0, -80(%rbp)
    movq $-1, -88(%rbp)
    movq $0, -96(%rbp)
.Lvega_map_project_scan:
    movq -96(%rbp), %rax
    movq -8(%rbp), %rcx
    cmpq 16(%rcx), %rax
    jae .Lvega_map_project_select
    leaq (%rax,%rax,2), %rdx
    shlq $4, %rdx
    addq 0(%rcx), %rdx
    cmpq $1, 0(%rdx)
    je .Lvega_map_project_live
    cmpq $0, 0(%rdx)
    je .Lvega_map_project_scan_next
    cmpq $2, 0(%rdx)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_map_project_scan_next
.Lvega_map_project_live:
    cmpq $0, 24(%rdx)
    je .Lvega_map_runtime_failure
    cmpq $0, 32(%rdx)
    je .Lvega_map_runtime_failure
    movq 40(%rdx), %r8
    cmpq $0, -104(%rbp)
    je .Lvega_map_project_candidate
    cmpq -72(%rbp), %r8
    jbe .Lvega_map_project_scan_next
.Lvega_map_project_candidate:
    cmpq -88(%rbp), %r8
    jae .Lvega_map_project_scan_next
    movq %r8, -88(%rbp)
    movq %rdx, -80(%rbp)
.Lvega_map_project_scan_next:
    incq -96(%rbp)
    jmp .Lvega_map_project_scan
.Lvega_map_project_select:
    movq -80(%rbp), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movq -48(%rbp), %rax
    cmpq $0, %rax
    jne .Lvega_map_project_value
    movq 8(%rcx), %rax
    jmp .Lvega_map_project_store
.Lvega_map_project_value:
    movq 16(%rcx), %rax
.Lvega_map_project_store:
    movq -16(%rbp), %rcx
    movq 0(%rcx), %rdx
    movq -64(%rbp), %rsi
    movq %rax, (%rdx,%rsi,8)
    leaq 8(%rcx), %rdi
    movq (%rdi), %rdx
    leaq (%rdx,%rsi,8), %rdi
    call lg_map_i64_next_id
    movq -16(%rbp), %rcx
    movq 8(%rcx), %rdx
    movq -64(%rbp), %rsi
    movq %rax, (%rdx,%rsi,8)
    movq -88(%rbp), %rax
    movq %rax, -72(%rbp)
    movq $1, -104(%rbp)
    incq -64(%rbp)
    jmp .Lvega_map_project_next
.Lvega_map_project_done:
    movq -16(%rbp), %rax
    movq $1, 56(%rax)
    leave
    ret
.Lvega_map_project_empty:
    movq -16(%rbp), %rax
    movq $0, 0(%rax)
    movq $0, 8(%rax)
    movq $1, 56(%rax)
    leave
    ret
.Lvega_map_project_alloc_ids_failed:
    movq -16(%rbp), %rax
    movq 0(%rax), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size lg_map_i64_project, .-lg_map_i64_project

