use super::imports::{
    field, FunctionEmitter, LIST_I64_ACTIVE, LIST_I64_WORDS, MAP_I64_ACTIVE, MAP_I64_WORDS,
};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn move_map_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    pub(super) fn copy_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", MAP_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    pub(super) fn move_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_map_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    pub(super) fn move_map_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    pub(super) fn move_list_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    pub(super) fn copy_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", LIST_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    pub(super) fn move_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_list_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    pub(super) fn move_list_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }
}
