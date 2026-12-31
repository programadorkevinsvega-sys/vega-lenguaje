use super::err;
use super::is_list_i64;
use super::is_list_string;
use super::is_nominal_owned_type;
use super::list_element_type;
use super::local_name;
use super::FunctionEmitter;
use super::Result;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_for_next_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        let Term::ForNext {
            iterable,
            pattern,
            body,
            exit,
            ..
        } = terminator
        else {
            return Err(err(
                &self.source.name,
                "emisor recibió un terminador distinto de ForNext",
            ));
        };

        let list_type = self.expression(*iterable)?.ty.clone();
        let element_type = list_element_type(&list_type).cloned();
        let struct_elements = element_type.as_ref().is_some_and(is_nominal_owned_type);
        let string_elements = is_list_string(&list_type);
        if !is_list_i64(&list_type) && !struct_elements && !string_elements {
            return Err(err(
                &self.source.name,
                format!(
                    "ForNext C no tiene iterador verificado para {:?}",
                    list_type
                ),
            ));
        }
        let binding = match pattern {
            crate::verified_ir::FrontendPattern::Bind(local) => {
                if Some(self.local_type(*local)?.0) != element_type.as_ref() {
                    return Err(err(
                        &self.source.name,
                        "binding de ForNext no coincide con el tipo del elemento",
                    ));
                }
                Some(*local)
            }
            crate::verified_ir::FrontendPattern::Wildcard => None,
            _ => {
                return Err(err(
                    &self.source.name,
                    "patrón de iteración no soportado para List[Int]",
                ));
            }
        };
        let view = if string_elements {
            self.list_string_view_expression(*iterable)?
        } else {
            self.list_view_expression(*iterable)?
        };
        self.output.push_str(&format!(
            "    if (!for_started_{}) {{ for_index_{} = 0; for_started_{} = true; }}\n",
            block_id, block_id, block_id
        ));
        self.output.push_str(&format!(
            "    if (for_index_{} < {}.len) {{\n",
            block_id, view
        ));
        if let Some(local) = binding {
            if struct_elements {
                self.output.push_str(&format!(
                    "        for_item_{} = &{}.ptr[for_index_{}];\n",
                    block_id, view, block_id
                ));
            } else if string_elements {
                self.output.push_str(&format!(
                    "        {} = lg_owned_str_clone_dynamic(&{}.ptr[for_index_{}]);\n",
                    local_name(local),
                    view,
                    block_id
                ));
            } else {
                self.output.push_str(&format!(
                    "        {} = lg_list_i64_at({}, for_index_{});\n",
                    local_name(local),
                    view,
                    block_id
                ));
            }
        }
        self.output.push_str(&format!(
                    "        ++for_index_{};\n        goto vega_block_{};\n    }} else {{\n        for_started_{} = false;\n        for_index_{} = 0;\n        goto vega_block_{};\n    }}\n",
                    block_id, body, block_id, block_id, exit
                ));
        Ok(())
    }
}
