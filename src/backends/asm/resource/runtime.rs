use super::*;

pub(super) fn map_i64_runtime() -> &'static str {
    r#"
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
"#
}
pub(super) fn map_i64_projection_runtime() -> &'static str {
    r#"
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
"#
}

pub(super) fn string_runtime() -> &'static str {
    r#"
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
"#
}

pub(super) fn struct_drop_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let layout = layout_type(ty)?;
    let crate::drop_glue::DropGlueBody::Struct { fields } = drop_body_for_layout(&layout, plans)?
    else {
        return None;
    };
    let width = layout_words(&layout, plans)?;
    let name = drop_runtime_name(ty)?;
    let mut body = format!(
        ".type {name}, @function\n{name}:\n    pushq %rbp\n    movq %rsp, %rbp\n    subq $16, %rsp\n    movq %rdi, -8(%rbp)\n    cmpq $1, 24(%rdi)\n    jne .Lvega_string_invalid_owner\n"
    );
    let mut offset = STRUCT_HEADER_WORDS;
    for field in fields {
        let field_ty = type_from_layout(&field.ty)?;
        if let Some(drop) = drop_runtime_name(&field_ty) {
            body.push_str(&format!(
                "    movq -8(%rbp), %r10\n    leaq {}(%r10), %rdi\n    call {drop}\n",
                offset * 8
            ));
        }
        offset = offset.checked_add(layout_words(&field.ty, plans)?)?;
    }
    body.push_str("    movq -8(%rbp), %r10\n");
    for index in 0..width {
        body.push_str(&format!("    movq $0, {}(%r10)\n", index * 8));
    }
    body.push_str("    leave\n    ret\n");
    body.push_str(&format!(".size {name}, .-{name}\n"));
    Some(body)
}

pub(super) fn list_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let element = list_element_type(ty)?;
    if !is_supported_list_type(ty) {
        return None;
    }
    let name = list_runtime_name(ty)?;
    let size = record_bytes(element, plans)?;
    let words = record_words(element, plans)?;
    let owned = is_owner_type(element);
    let temp_offset = size + 64;
    let move_clear = if owned {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n"
        )
    } else {
        String::new()
    };
    let clone_element = if let Some(symbol) = clone_runtime_name(element) {
        format!("    call {symbol}\n")
    } else {
        format!(
            "    movq -16(%rbp), %rsi\n    leaq -{temp_offset}(%rbp), %rdi\n    movq ${size}, %rcx\n    rep movsb\n"
        )
    };
    let clear_element_drop = drop_runtime_name(element)
        .filter(|_| is_owner_type(element))
        .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let mut output = format!(
        r#"
.type {name}_init, @function
{name}_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $4, -16(%rbp)
    jae .L{name}_init_capacity
    movq $4, -16(%rbp)
.L{name}_init_capacity:
    movq -16(%rbp), %rax
    movabsq ${max_capacity}, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, %rdi
    movq $1, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq -16(%rbp), %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .L{name}_init_ids_failed
    movq -8(%rbp), %r10
    movq -48(%rbp), %rcx
    movq %rcx, 0(%r10)
    movq %rax, 8(%r10)
    movq $0, 16(%r10)
    movq -16(%rbp), %rcx
    movq %rcx, 24(%r10)
    movq -24(%rbp), %rcx
    movq %rcx, 32(%r10)
    movq -32(%rbp), %rcx
    movq %rcx, 40(%r10)
    movq -40(%rbp), %rcx
    movq %rcx, 48(%r10)
    movq $1, 56(%r10)
    leave
    ret
.L{name}_init_ids_failed:
    movq -48(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size {name}_init, .-{name}_init

.type {name}_push, @function
{name}_push:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 24(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    jb .L{name}_push_store
    movq %rcx, %rax
    movabsq ${max_capacity}, %rdx
    cmpq %rdx, %rax
    jae .Lvega_map_runtime_failure
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, %rsi
    movq 0(%rdi), %rdi
    call realloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -32(%rbp), %rax
    movq %rax, %rsi
    shlq $3, %rsi
    movq 8(%r10), %rdi
    call realloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 8(%r10)
    movq -32(%rbp), %rax
    movq %rax, 24(%r10)
.L{name}_push_store:
    movq -8(%rbp), %r10
    movq -24(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq 0(%r10), %rax
    movq %rax, -40(%rbp)
    movq -16(%rbp), %rsi
    movq %rax, %rdi
    movq ${size}, %rcx
    rep movsb
{move_clear}    call lg_map_i64_next_id
    movq -8(%rbp), %r10
    movq -24(%rbp), %rdx
    movq 8(%r10), %rcx
    movq %rax, (%rcx,%rdx,8)
    incq 16(%r10)
    leave
    ret
.size {name}_push, .-{name}_push

.type {name}_push_clone, @function
{name}_push_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $(({temp_bytes} + 64 + 15) / 16 * 16), %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    leaq -{temp_offset}(%rbp), %rdi
    xorl %eax, %eax
    movq ${words}, %rcx
    rep stosq
    movq -8(%rbp), %r10
    movq -16(%rbp), %rdi
    leaq -{temp_offset}(%rbp), %rsi
    movq 32(%r10), %rdx
    movq 40(%r10), %rcx
    movq 48(%r10), %r8
{clone_element}    movq -8(%rbp), %rdi
    leaq -{temp_offset}(%rbp), %rsi
    call {name}_push
    leave
    ret
.size {name}_push_clone, .-{name}_push_clone

.type {name}_clone, @function
{name}_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rsi
    movq %rsi, -48(%rbp)
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {name}_init
    movq $0, -56(%rbp)
.L{name}_clone_loop:
    movq -56(%rbp), %rax
    cmpq -48(%rbp), %rax
    jae .L{name}_clone_done
    movq -8(%rbp), %r10
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq 0(%r10), %rax
    movq -16(%rbp), %rdi
    movq %rax, %rsi
    call {name}_push_clone
    incq -56(%rbp)
    jmp .L{name}_clone_loop
.L{name}_clone_done:
    leave
    ret
.size {name}_clone, .-{name}_clone
"#,
        max_capacity = 0x7fffffffffffffffu64 / size as u64,
        temp_bytes = size,
        temp_offset = temp_offset,
    );
    if *element != Type::I64 {
        let clear_body = format!(
            r#"
.type {name}_clear, @function
{name}_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    movq 24(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -16(%rbp)
    je .L{name}_clear_done
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.L{name}_clear_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .L{name}_clear_done
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
{clear_element_drop}    movq -40(%rbp), %rax
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
    movq ${words}, %rcx
    movq %rax, %rdi
    xorl %eax, %eax
    rep stosq
    incq -40(%rbp)
    jmp .L{name}_clear_loop
.L{name}_clear_done:
    movq -8(%rbp), %rax
    movq $0, 16(%rax)
    leave
    ret
.size {name}_clear, .-{name}_clear
"#,
            size = size,
            words = words,
        );
        output.push_str(&clear_body);
        let drop_body = format!(
            r#"
.type {name}_drop, @function
{name}_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    movq 24(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq %rax, -16(%rbp)
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq $0, -40(%rbp)
.L{name}_drop_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .L{name}_drop_release
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
{drop_body}    movq -40(%rbp), %rax
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
    movq ${words}, %rcx
    movq %rax, %rdi
    xorl %eax, %eax
    rep stosq
    incq -40(%rbp)
    jmp .L{name}_drop_loop
.L{name}_drop_release:
    movq -24(%rbp), %rdi
    call free@PLT
    movq -32(%rbp), %rdi
    call free@PLT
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
.size {name}_drop, .-{name}_drop
"#,
            drop_body = drop_runtime_name(element)
                .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
                .unwrap_or_default(),
        );
        output.push_str(&drop_body);
    }
    Some(output)
}

pub(super) fn map_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let (key_type, value_type) = map_types(ty)?;
    if !is_supported_map_type(ty) || is_map_i64_i64(ty) {
        return None;
    }
    let name = map_runtime_name(ty)?;
    let key_bytes = record_bytes(key_type, plans)?;
    let value_bytes = record_bytes(value_type, plans)?;
    let value_words = record_words(value_type, plans)?;
    let key_offset = 128usize;
    let value_offset = key_offset + key_bytes + value_bytes + 8;
    let clone_stack = (value_offset + value_bytes + 64).div_ceil(16) * 16;
    let option_words = value_words + 1;
    let key_move_clear = if is_owner_type(key_type) {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${}, %rcx\n    xorl %eax, %eax\n    rep stosq\n",
            record_words(key_type, plans)?
        )
    } else {
        String::new()
    };
    let value_move_clear = if is_owner_type(value_type) {
        format!("    movq -24(%rbp), %rdi\n    movq ${value_words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n")
    } else {
        String::new()
    };
    let clone_key_for_copy = if let Some(symbol) = clone_runtime_name(key_type) {
        format!(
            "    movq 40(%r10), %rdi\n    leaq -{key_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 40(%r10), %rsi\n    leaq -{key_offset}(%rbp), %rdi\n    movq ${key_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_value_for_copy = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rdi\n    leaq -{value_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rsi\n    leaq -{value_offset}(%rbp), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_get_value = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq 48(%r10), %rdi\n    leaq 8(%r11), %rsi\n    movq -32(%rbp), %rdx\n    movq -40(%rbp), %rcx\n    movq -48(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 48(%r10), %rsi\n    leaq 8(%r11), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let key_drop_incoming = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -16(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_stored = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq 48(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_stored = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq 40(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_clear = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq -48(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_clear = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -40(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let hash_body = if *key_type == Type::I64 {
        r#"
    movq (%rdi), %rax
    xorq %rsi, %rax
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
    ret
"#
    } else {
        r#"
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq 8(%rdi), %rcx
    testq %rcx, %rcx
    js .Lvega_map_runtime_failure
    movq 0(%rdi), %rdx
    testq %rdx, %rdx
    jne .L@NAME@_hash_string_ptr
    testq %rcx, %rcx
    jne .Lvega_map_runtime_failure
.L@NAME@_hash_string_ptr:
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movabsq $0xcbf29ce484222325, %rax
    xorq -16(%rbp), %rax
.L@NAME@_hash_loop:
    cmpq $0, -32(%rbp)
    je .L@NAME@_hash_finish
    movq -24(%rbp), %rcx
    movzbq (%rcx), %rdx
    xorq %rdx, %rax
    movabsq $0x100000001b3, %rcx
    imulq %rcx, %rax
    incq -24(%rbp)
    decq -32(%rbp)
    jmp .L@NAME@_hash_loop
.L@NAME@_hash_finish:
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
    leave
    ret
"#
    };
    let eq_body = if *key_type == Type::I64 {
        "    movq (%rdi), %rax\n    cmpq (%rsi), %rax\n    sete %al\n    movzbq %al, %rax\n    ret\n".to_string()
    } else {
        r#"
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq 8(%rdi), %rax
    cmpq 8(%rsi), %rax
    jne .L@NAME@_eq_false
    testq %rax, %rax
    je .L@NAME@_eq_true
    movq 0(%rdi), %rdi
    testq %rdi, %rdi
    je .Lvega_map_runtime_failure
    movq 0(%rsi), %rsi
    testq %rsi, %rsi
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %rdx
    movq 8(%rdx), %rdx
    call memcmp@PLT
    testl %eax, %eax
    sete %al
    movzbq %al, %rax
    leave
    ret
.L@NAME@_eq_false:
    xorl %eax, %eax
    leave
    ret
.L@NAME@_eq_true:
    movq $1, %rax
    leave
    ret
"#
        .to_string()
    };
    let projection_list_key = list_type_for(key_type);
    let projection_list_value = list_type_for(value_type);
    let option_clear = (0..option_words)
        .map(|word| format!("    movq $0, {}(%r11)\n", word * 8))
        .collect::<String>();
    let key_move_clear_set = if is_owner_type(key_type) {
        key_move_clear.clone()
    } else {
        String::new()
    };
    let value_move_clear_set = value_move_clear.clone();
    let mut output = format!(
        r#"
.type {name}_hash_key, @function
{name}_hash_key:
{hash_body}
.size {name}_hash_key, .-{name}_hash_key

.type {name}_key_eq, @function
{name}_key_eq:
{eq_body}
.size {name}_key_eq, .-{name}_key_eq

.type {name}_init, @function
{name}_init:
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
.L@NAME@_init_capacity:
    cmpq -16(%rbp), %rax
    jae .L@NAME@_init_allocate
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    jmp .L@NAME@_init_capacity
.L@NAME@_init_allocate:
    movabsq $0x07ffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq %rax, %rdi
    movq $64, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq $0, 8(%r10)
    movq -48(%rbp), %rax
    movq %rax, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    movq %rax, 40(%r10)
    movq -40(%rbp), %rax
    movq %rax, 48(%r10)
    movq $1, 56(%r10)
    movq $0, 64(%r10)
    leaq 24(%r10), %rdi
    movq $8, %rsi
    xorl %edx, %edx
    call getrandom@PLT
    cmpq $8, %rax
    jne .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq $1, 56(%r10)
    leave
    ret
.size {name}_init, .-{name}_init

.type {name}_find, @function
{name}_find:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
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
    movq -16(%rbp), %rdi
    movq -8(%rbp), %r10
    movq 24(%r10), %rsi
    call {name}_hash_key
    movq %rax, -32(%rbp)
    movq -24(%rbp), %rcx
    decq %rcx
    andq %rcx, %rax
    movq %rax, -40(%rbp)
    movq $0, -48(%rbp)
    movq $0, -56(%rbp)
.L@NAME@_find_loop:
    movq -8(%rbp), %rdi
    movq -40(%rbp), %rax
    shlq $6, %rax
    addq 0(%rdi), %rax
    movq %rax, -64(%rbp)
    movq 0(%rax), %rdx
    testq %rdx, %rdx
    je .L@NAME@_find_empty
    cmpq $2, %rdx
    je .L@NAME@_find_tombstone
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq -64(%rbp), %r10
    movq 8(%r10), %rax
    cmpq -32(%rbp), %rax
    jne .L@NAME@_find_next
    movq 40(%r10), %rdi
    movq -16(%rbp), %rsi
    call {name}_key_eq
    testq %rax, %rax
    jne .L@NAME@_find_found
    movq -8(%rbp), %rdi
    jmp .L@NAME@_find_next
.L@NAME@_find_empty:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L@NAME@_find_return_empty
    movq -64(%rbp), %rax
.L@NAME@_find_return_empty:
    xorl %edx, %edx
    leave
    ret
.L@NAME@_find_tombstone:
    cmpq $0, -48(%rbp)
    jne .L@NAME@_find_next
    movq -64(%rbp), %rax
    movq %rax, -48(%rbp)
.L@NAME@_find_next:
    incq -56(%rbp)
    movq -56(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .L@NAME@_find_exhausted
    incq -40(%rbp)
    movq -24(%rbp), %rax
    decq %rax
    andq %rax, -40(%rbp)
    movq -8(%rbp), %rdi
    jmp .L@NAME@_find_loop
.L@NAME@_find_found:
    movq -64(%rbp), %rax
    movq $1, %rdx
    leave
    ret
.L@NAME@_find_exhausted:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L@NAME@_find_exhausted_return
    xorl %eax, %eax
    xorl %edx, %edx
    leave
    ret
.L@NAME@_find_exhausted_return:
    xorl %edx, %edx
    leave
    ret
.size {name}_find, .-{name}_find
"#,
        name = name,
        hash_body = hash_body.replace("@NAME@", &name),
        eq_body = eq_body.replace("@NAME@", &name),
    );
    output = output.replace("@NAME@", &name);
    output.push_str(&format!(
        r#"
.type {name}_resize, @function
{name}_resize:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -16(%rbp)
    movq 16(%rdi), %rax
    movabsq $0x03ffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq %rax, %rdi
    movq $64, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -32(%rbp), %rax
    movq %rax, 16(%r10)
    movq $0, 8(%r10)
    movq $0, -48(%rbp)
.L{name}_resize_loop:
    movq -48(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .L{name}_resize_done
    shlq $6, %rax
    addq -16(%rbp), %rax
    movq %rax, -56(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_resize_next
    movq 8(%rax), %rcx
    movq -32(%rbp), %rdx
    decq %rdx
    andq %rdx, %rcx
.L{name}_resize_probe:
    movq %rcx, %rdx
    shlq $6, %rdx
    addq -40(%rbp), %rdx
    cmpq $0, 0(%rdx)
    je .L{name}_resize_place
    incq %rcx
    movq -32(%rbp), %rdx
    decq %rdx
    andq %rdx, %rcx
    jmp .L{name}_resize_probe
.L{name}_resize_place:
    movq -56(%rbp), %rsi
    movq %rdx, %rdi
    movq $8, %rcx
    rep movsq
    movq -8(%rbp), %r10
    incq 8(%r10)
.L{name}_resize_next:
    incq -48(%rbp)
    jmp .L{name}_resize_loop
.L{name}_resize_done:
    movq -16(%rbp), %rdi
    call free@PLT
    leave
    ret
.size {name}_resize, .-{name}_resize

.type {name}_set, @function
{name}_set:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
.L{name}_set_find:
    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    testq %rax, %rax
    je .L{name}_set_resize
    movq %rax, -32(%rbp)
    cmpq $1, %rdx
    je .L{name}_set_update
    movq -8(%rbp), %r10
    movq 8(%r10), %rax
    movq 16(%r10), %rcx
    cmpq %rcx, %rax
    jae .L{name}_set_resize
    movq ${key_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    movq ${value_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .L{name}_set_free_key
    movq %rax, -48(%rbp)
    movq -16(%rbp), %rsi
    movq -40(%rbp), %rdi
    movq ${key_bytes}, %rcx
    rep movsb
{key_move_clear_set}    movq -24(%rbp), %rsi
    movq -48(%rbp), %rdi
    movq ${value_bytes}, %rcx
    rep movsb
{value_move_clear_set}    movq -32(%rbp), %r10
    movq $1, 0(%r10)
    movq -8(%rbp), %r10
    movq 24(%r10), %rsi
    movq -40(%rbp), %rdi
    call {name}_hash_key
    movq -32(%rbp), %r10
    movq %rax, 8(%r10)
    movq -8(%rbp), %r10
    movq 64(%r10), %rax
    cmpq $-1, %rax
    je .Lvega_map_runtime_failure
    movq -32(%rbp), %r10
    movq %rax, 16(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq -48(%rbp), %rax
    movq %rax, 48(%r10)
    movq -8(%rbp), %r10
    incq 64(%r10)
    movq -32(%rbp), %r10
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 24(%r10)
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 32(%r10)
    movq -8(%rbp), %r10
    incq 8(%r10)
    movq -32(%rbp), %rax
    leave
    ret
.L{name}_set_update:
{key_drop_incoming}    movq -32(%rbp), %r10
{value_drop_stored}    movq -32(%rbp), %r10
    movq 48(%r10), %rdi
    call free@PLT
    movq -32(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
    movq ${value_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq -24(%rbp), %rsi
    movq %rax, %rdi
    movq ${value_bytes}, %rcx
    rep movsb
{value_move_clear_set}    movq -32(%rbp), %r10
    movq -48(%rbp), %rax
    movq %rax, 48(%r10)
    leaq 32(%r10), %rdi
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    leave
    ret
.L{name}_set_free_key:
    movq -40(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.L{name}_set_resize:
    movq -8(%rbp), %rdi
    call {name}_resize
    jmp .L{name}_set_find
.size {name}_set, .-{name}_set
"#,
        key_move_clear_set = key_move_clear_set,
        value_move_clear_set = value_move_clear_set,
        key_drop_incoming = key_drop_incoming,
        value_drop_stored = value_drop_stored,
    ));
    output.push_str(&format!(
        r#"
.type {name}_get, @function
{name}_get:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq -24(%rbp), %r11
{option_clear}    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    cmpq $1, %rdx
    jne .L{name}_get_done
    movq %rax, -56(%rbp)
    movq -56(%rbp), %r10
    movq 48(%r10), %rdi
    movq -24(%rbp), %r11
    leaq 8(%r11), %rsi
    movq -32(%rbp), %rdx
    movq -40(%rbp), %rcx
    movq -48(%rbp), %r8
{clone_get_value}
    movq -24(%rbp), %r11
    movq $1, 0(%r11)
.L{name}_get_done:
    leave
    ret
.size {name}_get, .-{name}_get

.type {name}_contains, @function
{name}_contains:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call {name}_find
    movq %rdx, %rax
    leave
    ret
.size {name}_contains, .-{name}_contains

.type {name}_remove, @function
{name}_remove:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq -24(%rbp), %r11
{option_clear}    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    cmpq $1, %rdx
    jne .L{name}_remove_done
    movq %rax, -56(%rbp)
    movq -56(%rbp), %r10
    movq 48(%r10), %rsi
    movq -24(%rbp), %r11
    leaq 8(%r11), %rdi
    movq ${value_bytes}, %rcx
    rep movsb
    movq -56(%rbp), %r10
{key_drop_stored}    movq -56(%rbp), %r10
    movq 40(%r10), %rdi
    call free@PLT
    movq -56(%rbp), %r10
    movq 48(%r10), %rdi
    call free@PLT
    movq -56(%rbp), %r10
    leaq 24(%r10), %rdi
    call lg_map_i64_retire_id
    movq -56(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
    movq -56(%rbp), %r10
    movq $2, 0(%r10)
    movq $0, 8(%r10)
    movq $0, 16(%r10)
    movq $0, 24(%r10)
    movq $0, 32(%r10)
    movq $0, 40(%r10)
    movq $0, 48(%r10)
    movq -8(%rbp), %r10
    decq 8(%r10)
    movq -24(%rbp), %r11
    movq $1, 0(%r11)
.L{name}_remove_done:
    leave
    ret
.size {name}_remove, .-{name}_remove

.type {name}_clear, @function
{name}_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $0, -16(%rbp)
.L{name}_clear_loop:
    movq -16(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_clear_done
    shlq $6, %rax
    addq 0(%r10), %rax
    movq %rax, -24(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_clear_reset
    movq 40(%rax), %rax
    movq %rax, -40(%rbp)
    movq -24(%rbp), %r10
    movq 48(%r10), %rax
    movq %rax, -48(%rbp)
{key_drop_clear}{value_drop_clear}    movq -40(%rbp), %rdi
    call free@PLT
    movq -48(%rbp), %rdi
    call free@PLT
    movq -24(%rbp), %r10
    leaq 24(%r10), %rdi
    call lg_map_i64_retire_id
    movq -24(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
.L{name}_clear_reset:
    movq -24(%rbp), %rdi
    movq $8, %rcx
    xorl %eax, %eax
    rep stosq
    incq -16(%rbp)
    jmp .L{name}_clear_loop
.L{name}_clear_done:
    movq -8(%rbp), %r10
    movq $0, 8(%r10)
    movq $0, 64(%r10)
    leave
    ret
.size {name}_clear, .-{name}_clear

.type {name}_drop, @function
{name}_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    call {name}_clear
    movq -8(%rbp), %rax
    movq 0(%rax), %rdi
    call free@PLT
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
.size {name}_drop, .-{name}_drop

.type {name}_project, @function
{name}_project:
    pushq %rbp
    movq %rsp, %rbp
    subq $128, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq 8(%rdi), %rsi
    movq %rsi, -56(%rbp)
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L{name}_project_init_values
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {key_list_name}_init
    jmp .L{name}_project_init_done
.L{name}_project_init_values:
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {value_list_name}_init
.L{name}_project_init_done:
    movq $0, -64(%rbp)
    movq $0, -72(%rbp)
.L{name}_project_output:
    movq -64(%rbp), %rax
    cmpq -56(%rbp), %rax
    jae .L{name}_project_done
    movq $0, -80(%rbp)
    movq $0, -88(%rbp)
    movq $-1, -96(%rbp)
    movq $0, -104(%rbp)
.L{name}_project_scan:
    movq -104(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_project_select
    shlq $6, %rax
    addq 0(%r10), %rax
    cmpq $1, 0(%rax)
    jne .L{name}_project_next
    movq 16(%rax), %rcx
    cmpq $0, -72(%rbp)
    je .L{name}_project_candidate
    cmpq -80(%rbp), %rcx
    jbe .L{name}_project_next
.L{name}_project_candidate:
    cmpq -96(%rbp), %rcx
    jae .L{name}_project_next
    movq %rcx, -96(%rbp)
    movq %rax, -88(%rbp)
.L{name}_project_next:
    incq -104(%rbp)
    jmp .L{name}_project_scan
.L{name}_project_select:
    movq -88(%rbp), %r10
    testq %r10, %r10
    je .Lvega_map_runtime_failure
    movq -48(%rbp), %rax
    cmpq $0, %rax
    jne .L{name}_project_value
    movq 40(%r10), %rsi
    jmp .L{name}_project_push
.L{name}_project_value:
    movq 48(%r10), %rsi
.L{name}_project_push:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L{name}_project_push_value
    movq -16(%rbp), %rdi
    call {key_list_name}_push_clone
    jmp .L{name}_project_push_done
.L{name}_project_push_value:
    movq -16(%rbp), %rdi
    call {value_list_name}_push_clone
.L{name}_project_push_done:
    movq -96(%rbp), %rax
    movq %rax, -80(%rbp)
    movq $1, -72(%rbp)
    incq -64(%rbp)
    jmp .L{name}_project_output
.L{name}_project_done:
    leave
    ret
.size {name}_project, .-{name}_project

.type {name}_keys, @function
{name}_keys:
    movq $0, %r9
    jmp {name}_project
.size {name}_keys, .-{name}_keys

.type {name}_values, @function
{name}_values:
    movq $1, %r9
    jmp {name}_project
.size {name}_values, .-{name}_values
"#,
        key_drop_clear = key_drop_clear,
        value_drop_clear = value_drop_clear,
        key_drop_stored = key_drop_stored,
        option_clear = option_clear,
        clone_get_value = clone_get_value,
        key_list_name = list_runtime_name(&projection_list_key)?,
        value_list_name = list_runtime_name(&projection_list_value)?,
    ));
    output.push_str(&format!(
        r#"
.type {name}_clone, @function
{name}_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq ${clone_stack}, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 8(%rdi), %rsi
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {name}_init
    movq $0, -48(%rbp)
.L{name}_clone_loop:
    movq -48(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_clone_done
    shlq $6, %rax
    addq 0(%r10), %rax
    movq %rax, -56(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_clone_next
    movq -56(%rbp), %r10
{clone_key_for_copy}{clone_value_for_copy}    movq -16(%rbp), %rdi
    leaq -{key_offset}(%rbp), %rsi
    leaq -{value_offset}(%rbp), %rdx
    call {name}_set
    movq -56(%rbp), %r10
    movq 16(%r10), %rdx
    movq %rdx, 16(%rax)
.L{name}_clone_next:
    incq -48(%rbp)
    jmp .L{name}_clone_loop
.L{name}_clone_done:
    movq -8(%rbp), %r10
    movq 64(%r10), %rax
    movq -16(%rbp), %r10
    movq %rax, 64(%r10)
    leave
    ret
.size {name}_clone, .-{name}_clone
"#,
        clone_key_for_copy = clone_key_for_copy,
        clone_value_for_copy = clone_value_for_copy,
    ));
    output = output.replace("@NAME@", &name);
    Some(output)
}
