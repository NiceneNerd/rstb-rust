use core::mem::size_of;

use roead::byml::borrow::Byml as BorrowedByml;

use super::cpp_classes::{AnimationInfo::*, sead};
use crate::Endian;

const OVERHEAD_WIIU: usize = 0xAC;
const OVERHEAD_NX: usize = 0xD0;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let (iter_size, size_t, anim_size, sword_blur_size, sword_blur_info_size) = match endian {
        Endian::Big => {
            let size_t = 0; // size_of::<u32>(); // Why does the WiiU version not care about non-trivially-destructible types?
            (
                super::ITER_CONST_WIIU,
                size_t,
                size_of::<Anim<u32>>(),
                size_of::<SwordBlur<u32>>(),
                size_of::<SwordBlurInfo<u32>>(),
            )
        }
        Endian::Little => (
            super::ITER_CONST_NX,
            size_of::<u64>(),
            size_of::<Anim<u64>>(),
            size_of::<SwordBlur<u64>>(),
            size_of::<SwordBlurInfo<u64>>(),
        ),
    };

    let b = BorrowedByml::from_binary(bytes).ok()?;
    let map = b.as_map().ok()?;
    let num_entries = map.len();

    // Check for empty map before subtracting one to avoid underflow.
    if num_entries == 0 {
        return u32::try_from(total_size).ok();
    }

    let mut num_anims = num_entries - 1;

    let num: usize;
    let mut allocate_anims: bool = false;
    if let Some(sword_blur) = map.get("_sword_blur") {
        let sword_blur_map = sword_blur.as_map().ok()?;
        let num_sword_blurs = sword_blur_map.len();
        num = num_sword_blurs.saturating_sub(1);
        if num_entries > 1 {
            allocate_anims = true;
        }
    } else {
        num = 0;
        num_anims = num_entries;
        allocate_anims = true;
    }

    if allocate_anims {
        total_size = total_size.checked_add(size_t)?;
        total_size = total_size.checked_add(num_anims.checked_mul(anim_size)?)?;
    }

    if num > 0 {
        total_size = total_size.checked_add(sword_blur_info_size)?;

        // Re-borrow safely instead of using unsafe/unwrap_unchecked.
        let sword_blur = map.get("_sword_blur")?;
        let sword_blur_map = sword_blur.as_map().ok()?;

        total_size = total_size.checked_add(iter_size)?;
        let sword_blur_total: usize = sword_blur_map
            .iter()
            .filter(|(k, _)| k.as_str().map_or(true, |s| s != "double_attack_anm_num"))
            .try_fold(0usize, |total, (_, v)| {
                let num_iter: usize = if v.as_array().is_ok() {
                    2
                } else if v.as_map().is_ok() {
                    1
                } else {
                    0
                };
                let iter_total = iter_size.checked_mul(num_iter)?.checked_mul(2)?;
                let matrix_total = get_num_matrices(&v)?
                    .checked_mul(size_of::<sead::Matrix34f>())?
                    .checked_mul(2)?;
                let entry_size = iter_total
                    .checked_add(size_t)?
                    .checked_add(sword_blur_size)?
                    .checked_add(matrix_total)?;
                total.checked_add(entry_size)
            })?;
        total_size = total_size.checked_add(sword_blur_total)?;
    }

    u32::try_from(total_size).ok()
}

fn get_num_matrices(byml: &BorrowedByml) -> Option<usize> {
    if let Ok(map) = byml.as_map() {
        if let Some(mtx) = map.get("mtx") {
            if let Ok(arr) = mtx.as_array() {
                return Some(arr.len());
            }
        }
        Some(0)
    } else if let Ok(array) = byml.as_array() {
        let mut total = 0usize;
        for item in array.iter() {
            if let Ok(map) = item.as_map() {
                if let Some(mtx) = map.get("mtx") {
                    if let Ok(arr) = mtx.as_array() {
                        total = total.checked_add(arr.len())?;
                    }
                }
            }
        }
        Some(total)
    } else {
        Some(0)
    }
}
