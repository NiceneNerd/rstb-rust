// TODO: Most of the WiiU classes have arbitrary values added to them
// that make the calculations work better. Test/have someone test the
// Switch version to see if it needs values added as well.

use core::mem::size_of;

use roead::aamp::borrow::ParameterIO;

use super::cpp_classes::{Physics::*, agl::Parameter, sead};
use super::helpers::{add, add_mul, count, fmt_name};
use crate::Endian;

const OVERHEAD_WIIU: usize = 0x120; // 0x8C;
const OVERHEAD_NX: usize = 0x100; // 0xD0;

pub fn parse_size(bytes: &[u8], endian: Endian) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }

    let mut total_size = match endian {
        Endian::Big => OVERHEAD_WIIU,
        Endian::Little => OVERHEAD_NX,
    };

    let a = ParameterIO::from_binary(bytes).ok()?;
    let (
        iter_size,
        size_t,
        rigidbodysetparam_size,
        rigidbodyparam_size,
        shapeparamobj_size,
        vertex_size,
        charactercontrollerparam_size,
        form_size,
        ragdollparam_size,
        edgerigidbodyparam_size,
        contactinfoparam_size,
        contactpointinfoparam_size,
        collisioninfoparam_size,
        clothsetparam_size,
        clothparam_size,
        edgerigidbodysetparam_size,
        supportboneparam_size,
    );
    match endian {
        Endian::Big => {
            iter_size = super::ITER_CONST_WIIU;
            size_t = 0; // size_of::<u32>(); // Why does the WiiU version not care about non-trivially-destructible types?
            rigidbodysetparam_size = size_of::<RigidBodySetParam<u32>>();
            rigidbodyparam_size = size_of::<RigidBodyParam<u32>>();
            shapeparamobj_size = size_of::<ShapeParamObj<u32>>();
            vertex_size = size_of::<Parameter<u32, sead::Vector3f>>();
            charactercontrollerparam_size = size_of::<CharacterControllerParam<u32>>();
            form_size = size_of::<Form<u32>>();
            ragdollparam_size = size_of::<RagdollParam<u32>>();
            contactinfoparam_size = size_of::<ContactInfoParam<u32>>();
            contactpointinfoparam_size = size_of::<ContactPointInfoParam<u32>>();
            collisioninfoparam_size = size_of::<CollisionInfoParam<u32>>();
            clothsetparam_size = size_of::<ClothSetParam<u32>>();
            clothparam_size = size_of::<ClothParam<u32>>();
            edgerigidbodysetparam_size = size_of::<EdgeRigidBodySetParam<u32>>();
            edgerigidbodyparam_size = size_of::<EdgeRigidBodyParam<u32>>();
            supportboneparam_size = size_of::<SupportBoneParam<u32>>();
        }
        Endian::Little => {
            iter_size = super::ITER_CONST_NX;
            size_t = size_of::<u64>();
            rigidbodysetparam_size = size_of::<RigidBodySetParam<u64>>();
            rigidbodyparam_size = size_of::<RigidBodyParam<u64>>();
            shapeparamobj_size = size_of::<ShapeParamObj<u64>>();
            vertex_size = size_of::<Parameter<u64, sead::Vector3f>>();
            charactercontrollerparam_size = size_of::<CharacterControllerParam<u64>>();
            form_size = size_of::<Form<u64>>();
            ragdollparam_size = size_of::<RagdollParam<u64>>();
            contactinfoparam_size = size_of::<ContactInfoParam<u64>>();
            contactpointinfoparam_size = size_of::<ContactPointInfoParam<u64>>();
            collisioninfoparam_size = size_of::<CollisionInfoParam<u64>>();
            clothsetparam_size = size_of::<ClothSetParam<u64>>();
            clothparam_size = size_of::<ClothParam<u64>>();
            edgerigidbodysetparam_size = size_of::<EdgeRigidBodySetParam<u64>>();
            edgerigidbodyparam_size = size_of::<EdgeRigidBodyParam<u64>>();
            supportboneparam_size = size_of::<SupportBoneParam<u64>>();
        }
    }

    let param_set = a.param_root.get_list("ParamSet")?;
    let param_set_header = param_set.get_object("ParamSetHeader")?;
    let num_rigid_body_sets = count(&param_set_header.get("use_rigid_body_set_num")?)?;
    if num_rigid_body_sets > 0 {
        add(&mut total_size, iter_size)?;
        add(&mut total_size, size_t)?;
        add_mul(&mut total_size, num_rigid_body_sets, rigidbodysetparam_size)?;
        let rigid_body_set_list = param_set.get_list("RigidBodySet")?;
        for i in 0..num_rigid_body_sets {
            let name = fmt_name(format_args!("RigidBodySet_{i}"))?;
            let rigid_body_set = rigid_body_set_list.get_list(&name)?;
            let num_rigid_bodies = count(
                &rigid_body_set
                    .get_object("RigidBodySetHeader")?
                    .get("num")?,
            )?;
            if num_rigid_bodies > 0 {
                add(&mut total_size, iter_size)?;
                add(&mut total_size, size_t)?;
                add_mul(&mut total_size, num_rigid_bodies, rigidbodyparam_size)?;
                for j in 0..num_rigid_bodies {
                    let name = fmt_name(format_args!("RigidBody_{j}"))?;
                    let rigid_body = rigid_body_set.get_list(&name)?;
                    let rigid_body_param = rigid_body.get_object("RigidBodyParam")?;
                    let num_shapes = match rigid_body_param.get("shape_num") {
                        Some(param) => count(&param)?,
                        None => 0,
                    };
                    if num_shapes > 0 {
                        add(&mut total_size, iter_size)?;
                        add(&mut total_size, size_t)?;
                        add_mul(&mut total_size, num_shapes, shapeparamobj_size)?;
                        for k in 0..num_shapes {
                            let name = fmt_name(format_args!("ShapeParam_{k}"))?;
                            let shape_param = rigid_body.get_object(&name)?;
                            let num_vertices = match shape_param.get("vertex_num") {
                                Some(param) => count(&param)?,
                                None => 0,
                            };
                            if num_vertices > 0 {
                                add(&mut total_size, iter_size)?;
                                add(&mut total_size, size_t)?;
                                add_mul(&mut total_size, num_vertices, vertex_size)?;
                            }
                        }
                    }
                }
            }
        }
    }

    if param_set_header
        .get("use_character_controller")?
        .as_bool()
        .ok()?
    {
        add(&mut total_size, charactercontrollerparam_size)?;
        let character_controller = param_set.get_list("CharacterController")?;
        let num_forms = count(
            &character_controller
                .get_object("CharacterControllerParam")?
                .get("form_num")?,
        )?;
        if num_forms > 0 {
            add(&mut total_size, iter_size)?;
            add(&mut total_size, size_t)?;
            add_mul(&mut total_size, num_forms, form_size)?;
            for i in 0..num_forms {
                let name = fmt_name(format_args!("Form_{i}"))?;
                let form = character_controller.get_list(&name)?;
                let num_shapes = count(&form.get_object("FormHeader")?.get("shape_num")?)?;
                if num_shapes > 0 {
                    add(&mut total_size, iter_size)?;
                    add(&mut total_size, size_t)?;
                    add_mul(&mut total_size, num_shapes, shapeparamobj_size)?;
                    for j in 0..num_shapes {
                        let name = fmt_name(format_args!("ShapeParam_{j}"))?;
                        let shape_param = form.get_object(&name)?;
                        let num_vertices = match shape_param.get("vertex_num") {
                            Some(param) => count(&param)?,
                            None => 0,
                        };
                        if num_vertices > 0 {
                            add(&mut total_size, iter_size)?;
                            add(&mut total_size, size_t)?;
                            add_mul(&mut total_size, num_vertices, vertex_size)?;
                        }
                    }
                }
            }
        }
    }

    if param_set_header.get("use_contact_info")?.as_bool().ok()? {
        add(&mut total_size, contactinfoparam_size)?;
        let rigid_contact_info_header = param_set
            .get_list("RigidContactInfo")?
            .get_object("RigidContactInfoHeader")?;
        let num_contact_point_info =
            count(&rigid_contact_info_header.get("contact_point_info_num")?)?;
        if num_contact_point_info > 0 {
            add(&mut total_size, iter_size)?;
            add(&mut total_size, size_t)?;
            add_mul(
                &mut total_size,
                num_contact_point_info,
                contactpointinfoparam_size,
            )?;
        }
        let num_collision_info = count(&rigid_contact_info_header.get("collision_info_num")?)?;
        if num_collision_info > 0 {
            add(&mut total_size, iter_size)?;
            add(&mut total_size, size_t)?;
            add_mul(&mut total_size, num_collision_info, collisioninfoparam_size)?;
        }
    }

    if param_set_header.get("use_support_bone")?.as_bool().ok()? {
        add(&mut total_size, supportboneparam_size)?;
    }

    if param_set_header.get("use_ragdoll")?.as_bool().ok()? {
        add(&mut total_size, ragdollparam_size)?;
    }

    if param_set_header.get("use_cloth")?.as_bool().ok()? {
        add(&mut total_size, clothsetparam_size)?;
        let num_cloth = count(
            &param_set
                .get_list("Cloth")?
                .get_object("ClothHeader")?
                .get("cloth_num")?,
        )?;
        if num_cloth > 0 {
            add(&mut total_size, iter_size)?;
            add(&mut total_size, size_t)?;
            add_mul(&mut total_size, num_cloth, clothparam_size)?;
        }
    }

    let num_edge_rigid_bodies = count(&param_set_header.get("use_edge_rigid_body_num")?)?;
    if num_edge_rigid_bodies > 0 {
        add(&mut total_size, edgerigidbodysetparam_size)?;
        add(&mut total_size, iter_size)?;
        add(&mut total_size, size_t)?;
        add_mul(
            &mut total_size,
            num_edge_rigid_bodies,
            edgerigidbodyparam_size,
        )?;
    }

    u32::try_from(total_size).ok()
}
