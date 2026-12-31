use crate::frontend_model::LayoutType;
/// Concrete target data model used by verified physical-layout calculation.
/// A profile describes storage layout only; it does not imply that a code
/// generator, calling convention or production runtime supports that target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TargetDataLayout {
    pub(crate) pointer_size: u64,
    pub(crate) pointer_align: u64,
    pub(crate) usize_size: u64,
    pub(crate) usize_align: u64,
    pub(crate) bool_size: u64,
    pub(crate) bool_align: u64,
    pub(crate) enum_tag_size: u64,
    pub(crate) enum_tag_align: u64,
    pub(crate) file_descriptor_size: u64,
    pub(crate) file_descriptor_align: u64,
}

impl TargetDataLayout {
    pub(crate) fn x86_64_sysv() -> Self {
        Self {
            pointer_size: 8,
            pointer_align: 8,
            usize_size: 8,
            usize_align: 8,
            bool_size: 1,
            bool_align: 1,
            enum_tag_size: 4,
            enum_tag_align: 4,
            file_descriptor_size: 4,
            file_descriptor_align: 4,
        }
    }

    /// AArch64 Linux LP64 storage profile. This permits target-specific layout
    /// verification only; the native ASM backend remains x86-64 System V.
    #[cfg(test)]
    pub(crate) fn aarch64_linux_aapcs64() -> Self {
        Self {
            pointer_size: 8,
            pointer_align: 8,
            usize_size: 8,
            usize_align: 8,
            bool_size: 1,
            bool_align: 1,
            enum_tag_size: 4,
            enum_tag_align: 4,
            file_descriptor_size: 4,
            file_descriptor_align: 4,
        }
    }

    pub(crate) fn verify(&self) -> Result<(), String> {
        for (name, size, align) in [
            ("pointer", self.pointer_size, self.pointer_align),
            ("usize", self.usize_size, self.usize_align),
            ("bool", self.bool_size, self.bool_align),
            ("enum tag", self.enum_tag_size, self.enum_tag_align),
            (
                "file descriptor",
                self.file_descriptor_size,
                self.file_descriptor_align,
            ),
        ] {
            if size == 0 || align == 0 || !align.is_power_of_two() {
                return Err(format!(
                    "TargetDataLayout inválido para {name}: size={size}, align={align}"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComputedFieldLayout {
    pub(crate) name: String,
    pub(crate) ty: LayoutType,
    pub(crate) offset: u64,
    pub(crate) size: u64,
    pub(crate) align: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComputedVariantLayout {
    pub(crate) name: String,
    pub(crate) fields: Vec<ComputedFieldLayout>,
    pub(crate) size: u64,
    pub(crate) align: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ComputedLayoutKind {
    Scalar,
    String,
    Error,
    Opaque,
    BuiltinHandle,
    Struct {
        fields: Vec<ComputedFieldLayout>,
    },
    Enum {
        tag_offset: u64,
        payload_offset: Option<u64>,
        variants: Vec<ComputedVariantLayout>,
    },
    Option {
        tag_offset: u64,
        payload_offset: u64,
    },
    Result {
        tag_offset: u64,
        payload_offset: u64,
    },
    List,
    Map {
        entry_fields: Vec<ComputedFieldLayout>,
        entry_size: u64,
        entry_align: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComputedTypeLayout {
    pub(crate) ty: LayoutType,
    pub(crate) size: u64,
    pub(crate) align: u64,
    pub(crate) kind: ComputedLayoutKind,
}
