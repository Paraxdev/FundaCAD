//! GPU time per part of a viewport frame, for the frame cost test. A normal build records nothing.

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn mark(_: &mut gpui_wgpu::wgpu::CommandEncoder, _: &'static str) {}

#[cfg(test)]
pub(crate) use on::{mark, start, take};

#[cfg(test)]
mod on {
    use std::cell::RefCell;

    use gpui_wgpu::wgpu;

    const MOST: u32 = 512;

    struct Marks {
        set: wgpu::QuerySet,
        names: Vec<&'static str>,
    }

    thread_local!(static MARKS: RefCell<Option<Marks>> = const { RefCell::new(None) });

    /// Everything recorded since the mark before counts as `name`.
    pub(crate) fn mark(encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        MARKS.with_borrow_mut(|m| {
            if let Some(m) = m.as_mut().filter(|m| m.names.len() < MOST as usize) {
                encoder.write_timestamp(&m.set, m.names.len() as u32);
                m.names.push(name);
            }
        });
    }

    /// Needs TIMESTAMP_QUERY and TIMESTAMP_QUERY_INSIDE_ENCODERS on `device`.
    pub(crate) fn start(device: &wgpu::Device, queue: &wgpu::Queue) {
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("pass time"),
            ty: wgpu::QueryType::Timestamp,
            count: MOST,
        });
        MARKS.set(Some(Marks { set, names: Vec::new() }));
        let mut encoder = device.create_command_encoder(&Default::default());
        mark(&mut encoder, "start");
        queue.submit(Some(encoder.finish()));
    }

    /// Waits for the GPU and gives each name's milliseconds since `start`, in the order first recorded.
    pub(crate) fn take(device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<(&'static str, f64)> {
        let Some(m) = MARKS.take() else { return Vec::new() };
        let size = m.names.len() as u64 * 8;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pass time"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&m.set, 0..m.names.len() as u32, &resolved, 0);
        encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, size);
        queue.submit(Some(encoder.finish()));
        read.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finished");
        let ticks: Vec<u64> = bytemuck::pod_collect_to_vec(&read.slice(..).get_mapped_range().expect("mapped"));
        let ms = f64::from(queue.get_timestamp_period()) / 1e6;
        let mut out: Vec<(&'static str, f64)> = Vec::new();
        for (&name, t) in m.names[1..].iter().zip(ticks.windows(2)) {
            let spent = t[1].saturating_sub(t[0]) as f64 * ms;
            match out.iter_mut().find(|(n, _)| *n == name) {
                Some((_, sum)) => *sum += spent,
                None => out.push((name, spent)),
            }
        }
        out
    }
}
