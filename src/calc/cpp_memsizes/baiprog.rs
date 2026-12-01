use std::mem::size_of;

use roead::aamp::{ParameterIO, ParameterList, ParameterObject};

use super::cpp_classes::{agl::Parameter, sead, AIProgram::*};
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x100;
const OVERHEAD_NX: usize = 0x1000;

struct BaiprogMeta {
    endian: Endian,
}

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let meta = BaiprogMeta { endian };

    let a = ParameterIO::from_binary(bytes).ok()?;

    meta.parse_aiactions(&a.param_root, &mut total_size, "AI")?;
    meta.parse_aiactions(&a.param_root, &mut total_size, "Action")?;
    meta.parse_behaviors(&a.param_root, &mut total_size)?;
    meta.parse_queries(&a.param_root, &mut total_size)?;

    if let Some(ai_idx_obj) = a.param_root.objects.get("DemoAIActionIdx") {
        meta.parse_aiactionidx(ai_idx_obj, &mut total_size);
    }
    if let Some(behavior_idx_obj) = a.param_root.objects.get("DemoBehaviorIdx") {
        meta.parse_behavioridx(behavior_idx_obj, &mut total_size);
    }

    Some(total_size as u32)
}

impl BaiprogMeta {
    #[inline]
    fn parse_aiactionidx(&self, obj: &ParameterObject, size: &mut usize) {
        *size += obj.len() * size_of::<u16>();
    }

    #[inline]
    fn parse_behavioridx(&self, obj: &ParameterObject, size: &mut usize) {
        *size += obj.len() * size_of::<u8>();
    }

    fn parse_aiactions(
        &self,
        root: &ParameterList,
        size: &mut usize,
        type_name: &str,
    ) -> Option<()> {
        let list = root.lists.get(type_name)?;
        let num = list.lists.len();
        if num == 0 {
            return Some(());
        }

        let aiactiondef_size = match self.endian {
            Endian::Big => size_of::<AIActionDef<u32>>(),
            Endian::Little => size_of::<AIActionDef<u64>>(),
        };
        *size += num * aiactiondef_size;

        for i in 0..num {
            let child = list.lists.get(format!("{type_name}_{i}"))?;
            if let Some(child_idx_obj) = child.objects.get("ChildIdx") {
                self.parse_aiactionidx(child_idx_obj, size);
            }

            if let Some(behavior_idx_obj) = child.objects.get("BehaviorIdx") {
                self.parse_behavioridx(behavior_idx_obj, size);
            }

            let class_name = child
                .objects
                .get("Def")?
                .get("ClassName")?
                .as_str()
                .ok()?;
            self.parse_defparams(class_name, type_name, child, size)?;
        }
        Some(())
    }

    fn parse_behaviors(&self, root: &ParameterList, size: &mut usize) -> Option<()> {
        let list = root.lists.get("Behavior")?;
        let num = list.lists.len();
        if num == 0 {
            return Some(());
        }

        let behaviordef_size = match self.endian {
            Endian::Big => size_of::<BehaviorDef<u32>>(),
            Endian::Little => size_of::<BehaviorDef<u64>>(),
        };
        *size += num * behaviordef_size;

        for i in 0..num {
            let child = list.lists.get(format!("Behavior_{i}"))?;
            let class_name = child
                .objects
                .get("Def")?
                .get("ClassName")?
                .as_str()
                .ok()?;
            self.parse_defparams(class_name, "Behavior", child, size)?;
        }
        Some(())
    }

    fn parse_queries(&self, root: &ParameterList, size: &mut usize) -> Option<()> {
        let list = root.lists.get("Query")?;
        let num = list.lists.len();
        if num == 0 {
            return Some(());
        }

        let querydef_size = match self.endian {
            Endian::Big => size_of::<QueryDef<u32>>(),
            Endian::Little => size_of::<QueryDef<u64>>(),
        };
        *size += num * querydef_size;

        for i in 0..num {
            let child = list.lists.get(format!("Query_{i}"))?;
            let class_name = child
                .objects
                .get("Def")?
                .get("ClassName")?
                .as_str()
                .ok()?;
            self.parse_defparams(class_name, "Query", child, size)?;
        }
        Some(())
    }

    fn parse_defparams(
        &self,
        class_name: &str,
        type_: &str,
        list: &ParameterList,
        size: &mut usize,
    ) -> Option<()> {
        // SInst is optional: no object means no static instance parameters.
        let sinst_obj = match list.objects.get("SInst") {
            Some(obj) => obj,
            None => return Some(()),
        };
        let sinst_num_params = sinst_obj.len();
        if sinst_num_params == 0 {
            return Some(());
        }

        // The game allocates one pointer per SInst param in the file...
        let ptr_size = match self.endian {
            Endian::Big => size_of::<u32>(),
            Endian::Little => size_of::<u64>(),
        };
        *size += sinst_num_params * ptr_size;

        // ...but then iterates the AIDef's declared params, discarding ones
        // the file doesn't have. Unknown AIDEF classes fail closed (1.0
        // panicked on these).
        let static_inst_params = crate::aidef::aidef_find_class(type_, class_name)?;

        for param in static_inst_params {
            // Inconsistency: AIDefs cannot have UInt, as doGetDef doesn't have
            // behavior for setting a param_type as AIDefParamType::UInt, but
            // the parser has behavior for them. Include it to match behavior
            if sinst_obj.get(param.name).is_some() {
                *size += match (param.ty, self.endian) {
                    ("Bool", Endian::Big) => size_of::<Parameter<u32, bool>>(),
                    ("Bool", Endian::Little) => size_of::<Parameter<u64, bool>>(),
                    ("UInt", Endian::Big) => size_of::<Parameter<u32, u32>>(),
                    ("UInt", Endian::Little) => size_of::<Parameter<u64, u32>>(),
                    ("Int", Endian::Big) => size_of::<Parameter<u32, i32>>(),
                    ("Int", Endian::Little) => size_of::<Parameter<u64, i32>>(),
                    ("Float", Endian::Big) => size_of::<Parameter<u32, f32>>(),
                    ("Float", Endian::Little) => size_of::<Parameter<u64, f32>>(),
                    ("String", Endian::Big) => size_of::<Parameter<u32, sead::SafeString<u32>>>(),
                    ("String", Endian::Little) => size_of::<Parameter<u64, sead::SafeString<u64>>>(),
                    ("Vec3", Endian::Big) => size_of::<Parameter<u32, sead::Vector3f>>(),
                    ("Vec3", Endian::Little) => size_of::<Parameter<u64, sead::Vector3f>>(),
                    _ => 0,
                };
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::parse_size;
    use crate::Endian;

    #[test]
    fn aidef_sizes_match_original_calculator() {
        let gerudo = std::fs::read("test/NpcGerudoQueenBattle.baiprog").unwrap();
        let armor = std::fs::read("test/Armor.baiprog").unwrap();

        assert_eq!(parse_size(&gerudo, Endian::Big), Some(4_990));
        assert_eq!(parse_size(&gerudo, Endian::Little), Some(12_990));
        assert_eq!(parse_size(&armor, Endian::Big), Some(2_604));
        assert_eq!(parse_size(&armor, Endian::Little), Some(8_416));
    }
}
