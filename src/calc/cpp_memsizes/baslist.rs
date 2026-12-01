use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::ASList::*;
use super::helpers;
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x28;
const OVERHEAD_NX: usize = 0x28;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let a = ParameterIO::from_binary(bytes).ok()?;
    let (iter_size, size_t, asdefine_size, cfdefine_size, cfpost_size, cfexcept_size, addres_size);
    match endian {
        Endian::Big => {
            iter_size = super::ITER_CONST_WIIU;
            size_t = 0; // size_of::<u32>(); // Why does the WiiU version not care about non-trivially-destructible types?
            asdefine_size = size_of::<ASDefine<u32>>();
            cfdefine_size = size_of::<CFDefine<u32>>();
            cfpost_size = size_of::<CFPost<u32>>();
            cfexcept_size = size_of::<CFExcept<u32>>();
            addres_size = size_of::<AddRes<u32>>();
        }
        Endian::Little => {
            iter_size = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            asdefine_size = size_of::<ASDefine<u64>>();
            cfdefine_size = size_of::<CFDefine<u64>>();
            cfpost_size = size_of::<CFPost<u64>>();
            cfexcept_size = size_of::<CFExcept<u64>>();
            addres_size = size_of::<AddRes<u64>>();
        }
    }

    if let Some(asdefine_list) = a.param_root.get_list("ASDefines") {
        let num_asdefines = asdefine_list.objects_len();
        if num_asdefines > 0 {
            helpers::add(&mut total_size, iter_size)?;
            helpers::add(&mut total_size, size_t)?;
            helpers::add_mul(&mut total_size, num_asdefines, asdefine_size)?;
            if let Some(cfdefine_list) = a.param_root.get_list("CFDefines") {
                let num_cfdefines = cfdefine_list.lists_len();
                if num_cfdefines > 0 {
                    helpers::add(&mut total_size, iter_size)?;
                    helpers::add(&mut total_size, size_t)?;
                    helpers::add_mul(&mut total_size, num_cfdefines, cfdefine_size)?;
                    for i in 0..num_cfdefines {
                        let cfdefine_name = helpers::fmt_name(format_args!("CFDefine_{i}"))?;
                        let cfdefine = cfdefine_list.get_list(&cfdefine_name)?;
                        if let Some(cfpost_list) = cfdefine.get_list("CFPosts") {
                            let num_cfposts = cfpost_list.objects_len();
                            if num_cfposts > 0 {
                                helpers::add(&mut total_size, iter_size)?;
                                helpers::add(&mut total_size, size_t)?;
                                helpers::add_mul(&mut total_size, num_cfposts, cfpost_size)?;
                            }
                        }
                        if let Some(cfexcept_obj) = cfdefine.get_object("CFExcepts") {
                            let num_cfexcepts = cfexcept_obj.len();
                            if num_cfexcepts > 0 {
                                helpers::add(&mut total_size, iter_size)?;
                                helpers::add(&mut total_size, size_t)?;
                                helpers::add_mul(&mut total_size, num_cfexcepts, cfexcept_size)?;
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(addreses_list) = a.param_root.get_list("AddReses") {
        let num_addreses = addreses_list.objects_len();
        if num_addreses > 0 {
            helpers::add(&mut total_size, iter_size)?;
            helpers::add(&mut total_size, size_t)?;
            helpers::add_mul(&mut total_size, num_addreses, addres_size)?;
        }
    }

    u32::try_from(total_size).ok()
}
