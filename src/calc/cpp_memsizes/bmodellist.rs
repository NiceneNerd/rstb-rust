use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::ModelList::*;
use super::helpers;
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x1C;
const OVERHEAD_NX: usize = 0x28;
const NUM_UNIT_MAX: usize = 8;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let a = ParameterIO::from_binary(bytes).ok()?;
    let (iter_const, size_t, anmtarget_size, modeldata_size, partial_size, unit_size);
    match endian {
        Endian::Big => {
            iter_const = super::ITER_CONST_WIIU;
            size_t = 0; // size_of::<u32>(); // Why does the WiiU version not care about non-trivially-destructible types?
            anmtarget_size = size_of::<AnmTarget<u32>>();
            modeldata_size = size_of::<ModelData<u32>>();
            partial_size = size_of::<Partial<u32>>();
            unit_size = size_of::<Unit<u32>>();
        }
        Endian::Little => {
            iter_const = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            anmtarget_size = size_of::<AnmTarget<u64>>();
            modeldata_size = size_of::<ModelData<u64>>();
            partial_size = size_of::<Partial<u64>>();
            unit_size = size_of::<Unit<u64>>();
        }
    }

    if let Some(modeldata) = a.param_root.get_list("ModelData") {
        let num_modeldata = modeldata.lists_len();
        if num_modeldata > 0 {
            helpers::add(&mut total_size, iter_const)?;
            helpers::add(&mut total_size, size_t)?;
            helpers::add_mul(&mut total_size, num_modeldata, modeldata_size)?;
            for i in 0..num_modeldata {
                let modeldata_name = helpers::fmt_name(format_args!("ModelData_{i}"))?;
                if let Some(model) = modeldata.get_list(&modeldata_name) {
                    if let Some(unit) = model.get_list("Unit") {
                        let num_unit = unit.objects_len().min(NUM_UNIT_MAX);
                        if num_unit > 0 {
                            helpers::add(&mut total_size, iter_const)?;
                            helpers::add(&mut total_size, size_t)?;
                            helpers::add_mul(&mut total_size, num_unit, unit_size)?;
                        }
                    }
                }
            }
        }
    }

    if let Some(anmtarget) = a.param_root.get_list("AnmTarget") {
        let num_anmtarget = anmtarget.lists_len().min(NUM_UNIT_MAX);
        if num_anmtarget > 0 {
            helpers::add(&mut total_size, iter_const)?;
            helpers::add(&mut total_size, size_t)?;
            helpers::add_mul(&mut total_size, num_anmtarget, anmtarget_size)?;
            for i in 0..num_anmtarget {
                let anmtarget_name = helpers::fmt_name(format_args!("AnmTarget_{i}"))?;
                if let Some(target) = anmtarget.get_list(&anmtarget_name) {
                    if let Some(partial) = target.get_list("Partial") {
                        let num_partial = partial.objects_len();
                        if num_partial > 0 {
                            helpers::add(&mut total_size, iter_const)?;
                            helpers::add(&mut total_size, size_t)?;
                            helpers::add_mul(&mut total_size, num_partial, partial_size)?;
                        }
                    }
                }
            }
        }
    }
    u32::try_from(total_size).ok()
}
