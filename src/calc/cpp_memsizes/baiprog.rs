use core::mem::size_of;

use roead::aamp::borrow::{ParameterIO, ParameterList, ParameterObject};

use super::cpp_classes::AIProgram::*;
use super::cpp_classes::agl::Parameter;
use super::helpers;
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

    if let Some(ai_idx_obj) = a.param_root.get_object("DemoAIActionIdx") {
        meta.parse_aiactionidx(&ai_idx_obj, &mut total_size)?;
    }
    if let Some(behavior_idx_obj) = a.param_root.get_object("DemoBehaviorIdx") {
        meta.parse_behavioridx(&behavior_idx_obj, &mut total_size)?;
    }

    u32::try_from(total_size).ok()
}

impl BaiprogMeta {
    #[inline]
    fn parse_aiactionidx(&self, obj: &ParameterObject, size: &mut usize) -> Option<()> {
        helpers::add_mul(size, obj.len(), size_of::<u16>())
    }

    #[inline]
    fn parse_behavioridx(&self, obj: &ParameterObject, size: &mut usize) -> Option<()> {
        helpers::add_mul(size, obj.len(), size_of::<u8>())
    }

    fn parse_aiactions(
        &self,
        root: &ParameterList,
        size: &mut usize,
        type_name: &str,
    ) -> Option<()> {
        let list = root.get_list(type_name)?;
        let num = list.lists_len();
        if num == 0 {
            return Some(());
        }

        let aiactiondef_size = match self.endian {
            Endian::Big => size_of::<AIActionDef<u32>>(),
            Endian::Little => size_of::<AIActionDef<u64>>(),
        };
        helpers::add_mul(size, num, aiactiondef_size)?;

        for i in 0..num {
            let child_name = helpers::fmt_name(format_args!("{type_name}_{i}"))?;
            let child = list.get_list(&child_name)?;
            if let Some(child_idx_obj) = child.get_object("ChildIdx") {
                self.parse_aiactionidx(&child_idx_obj, size)?;
            }

            if let Some(behavior_idx_obj) = child.get_object("BehaviorIdx") {
                self.parse_behavioridx(&behavior_idx_obj, size)?;
            }

            let def_obj = child.get_object("Def")?;
            let class_name_param = def_obj.get("ClassName")?;
            let class_name = class_name_param.as_str().ok()?;
            self.parse_defparams(class_name, type_name, &child, size)?;
        }
        Some(())
    }

    fn parse_behaviors(&self, root: &ParameterList, size: &mut usize) -> Option<()> {
        let list = root.get_list("Behavior")?;
        let num = list.lists_len();
        if num == 0 {
            return Some(());
        }

        let behaviordef_size = match self.endian {
            Endian::Big => size_of::<BehaviorDef<u32>>(),
            Endian::Little => size_of::<BehaviorDef<u64>>(),
        };
        helpers::add_mul(size, num, behaviordef_size)?;

        for i in 0..num {
            let child_name = helpers::fmt_name(format_args!("Behavior_{i}"))?;
            let child = list.get_list(&child_name)?;
            let def_obj = child.get_object("Def")?;
            let class_name_param = def_obj.get("ClassName")?;
            let class_name = class_name_param.as_str().ok()?;
            self.parse_defparams(class_name, "Behavior", &child, size)?;
        }
        Some(())
    }

    fn parse_queries(&self, root: &ParameterList, size: &mut usize) -> Option<()> {
        let list = root.get_list("Query")?;
        let num = list.lists_len();
        if num == 0 {
            return Some(());
        }

        let querydef_size = match self.endian {
            Endian::Big => size_of::<QueryDef<u32>>(),
            Endian::Little => size_of::<QueryDef<u64>>(),
        };
        helpers::add_mul(size, num, querydef_size)?;

        for i in 0..num {
            let child_name = helpers::fmt_name(format_args!("Query_{i}"))?;
            let child = list.get_list(&child_name)?;
            let def_obj = child.get_object("Def")?;
            let class_name_param = def_obj.get("ClassName")?;
            let class_name = class_name_param.as_str().ok()?;
            self.parse_defparams(class_name, "Query", &child, size)?;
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
        let Some(sinst_obj) = list.get_object("SInst") else {
            return Some(());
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
        helpers::add_mul(size, sinst_num_params, ptr_size)?;

        // ...but then iterates the AIDef's declared params, discarding ones
        // the file doesn't have. Unknown AIDEF classes fail closed.
        let static_inst_params = crate::aidef::aidef_find_class(type_, class_name)?;

        for param in static_inst_params {
            if sinst_obj.get(param.name).is_some() {
                let param_size = match (param.ty, self.endian) {
                    ("Bool", Endian::Big) => size_of::<Parameter<u32, bool>>(),
                    ("Bool", Endian::Little) => size_of::<Parameter<u64, bool>>(),
                    ("UInt", Endian::Big) => size_of::<Parameter<u32, u32>>(),
                    ("UInt", Endian::Little) => size_of::<Parameter<u64, u32>>(),
                    ("Int", Endian::Big) => size_of::<Parameter<u32, i32>>(),
                    ("Int", Endian::Little) => size_of::<Parameter<u64, i32>>(),
                    ("Float", Endian::Big) => size_of::<Parameter<u32, f32>>(),
                    ("Float", Endian::Little) => size_of::<Parameter<u64, f32>>(),
                    ("String", Endian::Big) => {
                        size_of::<Parameter<u32, super::cpp_classes::sead::SafeString<u32>>>()
                    }
                    ("String", Endian::Little) => {
                        size_of::<Parameter<u64, super::cpp_classes::sead::SafeString<u64>>>()
                    }
                    ("Vec3", Endian::Big) => {
                        size_of::<Parameter<u32, super::cpp_classes::sead::Vector3f>>()
                    }
                    ("Vec3", Endian::Little) => {
                        size_of::<Parameter<u64, super::cpp_classes::sead::Vector3f>>()
                    }
                    // ForceChangeAction's legacy Tree parameter has no
                    // additional Parameter allocation in the original model.
                    ("Tree", _) => 0,
                    _ => return None,
                };
                helpers::add(size, param_size)?;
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
    fn optional_sinst_matches_original_calculator() {
        let gerudo = std::fs::read("test/NpcGerudoQueenBattle.baiprog").unwrap();
        let armor = std::fs::read("test/Armor.baiprog").unwrap();

        assert_eq!(parse_size(&gerudo, Endian::Big), Some(4_990));
        assert_eq!(parse_size(&gerudo, Endian::Little), Some(12_990));
        assert_eq!(parse_size(&armor, Endian::Big), Some(2_604));
        assert_eq!(parse_size(&armor, Endian::Little), Some(8_416));
    }
}
