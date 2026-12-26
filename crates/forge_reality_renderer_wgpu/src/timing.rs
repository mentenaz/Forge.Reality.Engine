// SPDX-License-Identifier: GPL-3.0-or-later
//! GPU timestamps for measured frames.

use crate::RenderError;
pub(crate) const TIMESTAMP_QUERY_COUNT: u32 = 2;

pub(crate) struct TimestampQueries {
    pub(crate) query_set: wgpu::QuerySet,
    pub(crate) resolve_buffer: wgpu::Buffer,
    pub(crate) readback_buffer: wgpu::Buffer,
}

pub(crate) fn create_timestamp_queries(
    device: &wgpu::Device,
    supported: bool,
) -> Option<TimestampQueries> {
    supported.then(|| TimestampQueries {
        query_set: device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("forge_reality_timestamp_queries"),
            count: TIMESTAMP_QUERY_COUNT,
            ty: wgpu::QueryType::Timestamp,
        }),
        resolve_buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_timestamp_resolve"),
            size: u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
        readback_buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_timestamp_readback"),
            size: u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }),
    })
}

pub(crate) fn read_gpu_duration(
    queries: &TimestampQueries,
    timestamp_period: f32,
) -> Result<std::time::Duration, RenderError> {
    if !(timestamp_period.is_finite() && timestamp_period > 0.0) {
        return Err(RenderError::Gpu {
            what: "GPU timestamp period is invalid",
            source: None,
        });
    }
    let mapped = queries
        .readback_buffer
        .slice(..)
        .get_mapped_range()
        .map_err(RenderError::gpu(
            "Could not access mapped GPU timestamp buffer",
        ))?;
    let timestamps = bytemuck::try_cast_slice::<u8, u64>(&mapped)
        .map_err(|_| RenderError::Internal("GPU timestamp results have an invalid layout"))?;
    let start = *timestamps.first().ok_or(RenderError::Internal(
        "GPU start timestamp was not returned",
    ))?;
    let end = *timestamps
        .get(1)
        .ok_or(RenderError::Internal("GPU end timestamp was not returned"))?;
    drop(mapped);
    queries.readback_buffer.unmap();

    let elapsed_nanoseconds = end.wrapping_sub(start) as f64 * f64::from(timestamp_period);
    if !(elapsed_nanoseconds.is_finite() && elapsed_nanoseconds >= 0.0) {
        return Err(RenderError::Gpu {
            what: "GPU timestamp duration is invalid",
            source: None,
        });
    }
    Ok(std::time::Duration::from_secs_f64(
        elapsed_nanoseconds / 1_000_000_000.0,
    ))
}
