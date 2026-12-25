use super::*;
use wgpu::{DeviceType, Features};

#[test]
fn only_a_gpu_in_the_cpus_memory_maps_its_buffers() {
    let has = Features::MAPPABLE_PRIMARY_BUFFERS | Features::SHADER_F16;
    assert_eq!(sharing(has, DeviceType::IntegratedGpu), Features::MAPPABLE_PRIMARY_BUFFERS);
    assert_eq!(sharing(Features::SHADER_F16, DeviceType::IntegratedGpu), Features::empty());
    for other in [DeviceType::DiscreteGpu, DeviceType::VirtualGpu, DeviceType::Cpu, DeviceType::Other] {
        assert_eq!(sharing(has, other), Features::empty(), "{other:?}");
    }
}
