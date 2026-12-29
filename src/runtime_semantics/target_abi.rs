#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetArchitecture {
    X86_64,
    AArch64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallingConvention {
    SystemV,
    Aapcs64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetAbiProfile {
    pub triple: String,
    pub architecture: TargetArchitecture,
    pub pointer_width: u8,
    pub little_endian: bool,
    pub stack_alignment: u8,
    pub calling_convention: CallingConvention,
}

impl TargetAbiProfile {
    pub fn x86_64_linux() -> Self {
        Self {
            triple: "x86_64-unknown-linux-gnu".into(),
            architecture: TargetArchitecture::X86_64,
            pointer_width: 64,
            little_endian: true,
            stack_alignment: 16,
            calling_convention: CallingConvention::SystemV,
        }
    }

    pub fn aarch64_linux() -> Self {
        Self {
            triple: "aarch64-unknown-linux-gnu".into(),
            architecture: TargetArchitecture::AArch64,
            pointer_width: 64,
            little_endian: true,
            stack_alignment: 16,
            calling_convention: CallingConvention::Aapcs64,
        }
    }

    pub fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.triple.is_empty() {
            errors.push("perfil ABI sin target triple".into());
        }
        if self.pointer_width != 64 {
            errors.push("los perfiles Vega actuales requieren punteros de 64 bits".into());
        }
        if !self.little_endian {
            errors.push("el perfil ABI big-endian no está implementado".into());
        }
        if self.stack_alignment != 16 {
            errors.push("el ABI seleccionado requiere alineación de stack de 16 bytes".into());
        }
        let expected = match self.architecture {
            TargetArchitecture::X86_64 => CallingConvention::SystemV,
            TargetArchitecture::AArch64 => CallingConvention::Aapcs64,
        };
        if self.calling_convention != expected {
            errors.push("calling convention incompatible con la arquitectura".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}
