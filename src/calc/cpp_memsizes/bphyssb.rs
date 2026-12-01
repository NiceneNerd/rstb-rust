use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::SupportBone::*;
use super::helpers;
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x18;
const OVERHEAD_NX: usize = 0x28;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let (
        iter_size,
        size_t,
        bone_size,
        connection_linear_size,
        connection_curve_size,
        output_single_size,
        output_double_size,
        main_bone_size,
        support_bone_size,
    );
    match endian {
        Endian::Big => {
            iter_size = super::ITER_CONST_WIIU;
            size_t = 0; // Wii U does not count destruction of these trivially held pointers.
            bone_size = size_of::<Bone<u32>>();
            connection_linear_size = size_of::<ConnectionLinear<u32>>();
            connection_curve_size = size_of::<ConnectionCurve<u32>>();
            output_single_size = size_of::<OutputSingle<u32>>();
            output_double_size = size_of::<OutputDouble<u32>>();
            main_bone_size = size_of::<MainBone<u32>>();
            support_bone_size = size_of::<SupportBone<u32>>();
        }
        Endian::Little => {
            iter_size = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            bone_size = size_of::<Bone<u64>>();
            connection_linear_size = size_of::<ConnectionLinear<u64>>();
            connection_curve_size = size_of::<ConnectionCurve<u64>>();
            output_single_size = size_of::<OutputSingle<u64>>();
            output_double_size = size_of::<OutputDouble<u64>>();
            main_bone_size = size_of::<MainBone<u64>>();
            support_bone_size = size_of::<SupportBone<u64>>();
        }
    }

    let a = ParameterIO::from_binary(bytes).ok()?;
    if let Some(header) = a.param_root.get_object("support_bone_header") {
        let mut add_entries = |name, entry_size| -> Option<()> {
            let count = helpers::count(&header.get(name)?)?;
            if count > 0 {
                helpers::add(&mut total_size, iter_size)?;
                helpers::add(&mut total_size, size_t)?;
                helpers::add_mul(&mut total_size, count, entry_size)?;
            }
            Some(())
        };
        add_entries("bone_num", bone_size)?;
        add_entries("connection_linear_num", connection_linear_size)?;
        add_entries("connection_curve_num", connection_curve_size)?;
        add_entries("output_single_num", output_single_size)?;
        add_entries("output_double_num", output_double_size)?;
        add_entries("main_bone_num", main_bone_size)?;
        add_entries("support_bone_num", support_bone_size)?;
    }

    u32::try_from(total_size).ok()
}
