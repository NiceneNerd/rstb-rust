use roead::aamp::borrow::ParameterIO;

use super::helpers;
use crate::Endian;

const TAG_SIZE: usize = size_of::<u32>();

const BASE_OVERHEAD_WIIU: usize = 0x34;
const BASE_OVERHEAD_NX: usize = 0x20;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size: usize = match endian {
        Endian::Big => BASE_OVERHEAD_WIIU,
        Endian::Little => BASE_OVERHEAD_NX,
    };
    let a = ParameterIO::from_binary(bytes).ok()?;
    let iter_const = match endian {
        Endian::Big => super::ITER_CONST_WIIU,
        Endian::Little => super::ITER_CONST_NX,
    };

    if let Some(tags) = a.param_root.get_object("Tags") {
        let tags_num = tags.len();
        if tags_num > 0 {
            helpers::add(&mut total_size, iter_const)?;
        }
        helpers::add_mul(&mut total_size, tags_num, TAG_SIZE)?;
    }

    u32::try_from(total_size).ok()
}
