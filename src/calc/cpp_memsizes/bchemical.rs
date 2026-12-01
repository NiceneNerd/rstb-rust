use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::Chemical::*;
use super::helpers;
use crate::Endian;

// TODO: Figure out why this list iter takes 0x20 instead of 0x10 for WiiU
const OVERHEAD_WIIU: usize = 0x0;
const OVERHEAD_NX: usize = 0x0;
const HEADER_OVERHEAD_WIIU: usize = 0x10;
const HEADER_OVERHEAD_NX: usize = 0x18;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let a = ParameterIO::from_binary(bytes).ok()?;
    let (header_overhead, iter_overhead, size_t, shape_size, rigid_size);
    match endian {
        Endian::Big => {
            header_overhead = HEADER_OVERHEAD_WIIU;
            iter_overhead = super::ITER_CONST_WIIU;
            size_t = 0; // Wii U does not count destruction of these trivially held pointers.
            shape_size = size_of::<Shape<u32>>();
            rigid_size = size_of::<Rigid<u32>>();
        }
        Endian::Little => {
            header_overhead = HEADER_OVERHEAD_NX;
            iter_overhead = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            shape_size = size_of::<Shape<u64>>();
            rigid_size = size_of::<Rigid<u64>>();
        }
    }

    if let Some(root) = a.param_root.get_list("chemical_root") {
        if let Some(header) = root.get_object("chemical_header") {
            helpers::add(&mut total_size, header_overhead)?;
            if let Some(res_shape_num) = header.get("res_shape_num") {
                let num_sets = helpers::count(&res_shape_num)?;
                if num_sets > 0 {
                    helpers::add(&mut total_size, iter_overhead)?;
                    helpers::add(&mut total_size, size_t)?;
                    helpers::add_mul(&mut total_size, num_sets, shape_size)?;
                    helpers::add(&mut total_size, iter_overhead)?;
                    helpers::add(&mut total_size, size_t)?;
                    helpers::add_mul(&mut total_size, num_sets, rigid_size)?;
                }
            }
        }
    }
    u32::try_from(total_size).ok()
}
