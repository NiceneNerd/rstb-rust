use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::DropTable::*;
use super::helpers;
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x0;
const OVERHEAD_NX: usize = 0x0;
const HEADER_OVERHEAD_WIIU: usize = 0x20;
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
    let (iter_size, size_t, header_size, table_size, item_size);
    match endian {
        Endian::Big => {
            iter_size = super::ITER_CONST_WIIU;
            size_t = 0; // size_of::<u32>(); // Why does the WiiU version not care about non-trivially-destructible types?
            header_size = HEADER_OVERHEAD_WIIU;
            table_size = size_of::<Table<u32>>();
            item_size = size_of::<Item<u32>>();
        }
        Endian::Little => {
            iter_size = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            header_size = HEADER_OVERHEAD_NX;
            table_size = size_of::<Table<u64>>();
            item_size = size_of::<Item<u64>>();
        }
    }

    if let Some(header) = a.param_root.get_object("Header") {
        helpers::add(&mut total_size, header_size)?;
        if let Some(num_tables_param) = header.get("TableNum") {
            let num_tables = helpers::count(&num_tables_param)?;
            if num_tables > 0 {
                helpers::add(&mut total_size, iter_size)?;
                helpers::add(&mut total_size, size_t)?;
                helpers::add_mul(&mut total_size, num_tables, table_size)?;
            }
            for i in 0..num_tables {
                let table_id = helpers::fmt_name(format_args!("Table{:02}", i + 1))?;
                let table_name_param = header.get(&table_id)?;
                let table_name = table_name_param.as_str().ok()?;
                if let Some(table) = a.param_root.get_object(table_name) {
                    let num_items = helpers::count(&table.get("ColumnNum")?)?;
                    if num_items > 0 {
                        helpers::add(&mut total_size, iter_size)?;
                        helpers::add(&mut total_size, size_t)?;
                        helpers::add_mul(&mut total_size, num_items, item_size)?;
                    }
                }
            }
        }
    }
    u32::try_from(total_size).ok()
}
