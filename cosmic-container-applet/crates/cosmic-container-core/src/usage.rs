//! What containers use of the computer: CPU and memory while they run, and disk space.

use crate::wire;

/// One reading of a container's counters. CPU use is the change between two readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sample {
    /// CPU time the container used, in nanoseconds.
    pub cpu_total: u64,
    /// CPU time the whole computer used, in nanoseconds.
    pub system: u64,
    pub cpus: u32,
    pub memory: u64,
    pub memory_limit: u64,
}

impl Sample {
    /// The docker CLI's reading: memory without the page cache the kernel can drop.
    pub fn from_stats(stats: &wire::Stats) -> Self {
        let cpu = &stats.cpu_stats;
        let cpus = if cpu.online_cpus > 0 {
            cpu.online_cpus
        } else {
            cpu.cpu_usage
                .percpu_usage
                .as_ref()
                .and_then(|per_cpu| u32::try_from(per_cpu.len()).ok())
                .filter(|count| *count > 0)
                .unwrap_or(1)
        };
        let memory = &stats.memory_stats;
        let cache = memory.stats.as_ref().and_then(|stats| {
            ["inactive_file", "total_inactive_file"]
                .iter()
                .find_map(|key| stats.get(*key)?.as_u64())
        });
        Self {
            cpu_total: cpu.cpu_usage.total_usage,
            system: cpu.system_cpu_usage,
            cpus,
            memory: memory.usage.saturating_sub(cache.unwrap_or(0)),
            memory_limit: memory.limit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Usage {
    /// Percent of one CPU, as `docker stats` shows it: 200 is two CPUs fully used. Unknown until
    /// there are two readings.
    pub cpu: Option<f64>,
    pub memory: u64,
    pub memory_limit: u64,
}

impl Usage {
    #[allow(clippy::cast_precision_loss)]
    pub fn between(before: Option<&Sample>, now: &Sample) -> Self {
        let cpu = before.and_then(|before| {
            let used = now.cpu_total.checked_sub(before.cpu_total)?;
            let all = now
                .system
                .checked_sub(before.system)
                .filter(|all| *all > 0)?;
            Some(used as f64 / all as f64 * f64::from(now.cpus) * 100.0)
        });
        Self {
            cpu,
            memory: now.memory,
            memory_limit: now.memory_limit,
        }
    }
}

/// How much of one kind there is, and how much of it nothing uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub count: u64,
    pub total: u64,
    pub reclaimable: u64,
}

impl Size {
    fn from_total(total: &wire::DfTotal) -> Self {
        Self {
            count: positive(total.total_count),
            total: positive(total.total_size),
            reclaimable: positive(total.reclaimable),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Disk {
    pub images: Size,
    pub containers: Size,
    pub volumes: Size,
    pub build_cache: Size,
}

fn positive(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn count<T>(items: &[T]) -> u64 {
    u64::try_from(items.len()).unwrap_or(u64::MAX)
}

impl Disk {
    /// Docker's own totals when it sends them, else added up like `docker system df` does.
    pub fn from_df(df: &wire::Df) -> Self {
        Self {
            images: df
                .image_usage
                .as_ref()
                .map_or_else(|| images(df), Size::from_total),
            containers: df
                .container_usage
                .as_ref()
                .map_or_else(|| containers(df), Size::from_total),
            volumes: df
                .volume_usage
                .as_ref()
                .map_or_else(|| volumes(df), Size::from_total),
            build_cache: df
                .build_cache_usage
                .as_ref()
                .map_or_else(|| build_cache(df), Size::from_total),
        }
    }

    pub fn total(&self) -> u64 {
        [self.images, self.containers, self.volumes, self.build_cache]
            .iter()
            .map(|size| size.total)
            .sum()
    }
}

fn images(df: &wire::Df) -> Size {
    let images = df.images.as_deref().unwrap_or_default();
    let unique = |image: &wire::DfImage| positive(image.size - image.shared_size.max(0));
    let total = if df.layers_size > 0 {
        positive(df.layers_size)
    } else {
        images.iter().map(|image| positive(image.size)).sum()
    };
    Size {
        count: count(images),
        total,
        reclaimable: images
            .iter()
            .filter(|image| image.containers == 0)
            .map(unique)
            .sum(),
    }
}

fn containers(df: &wire::Df) -> Size {
    let containers = df.containers.as_deref().unwrap_or_default();
    Size {
        count: count(containers),
        total: containers.iter().map(|c| positive(c.size_rw)).sum(),
        reclaimable: containers
            .iter()
            .filter(|c| c.state != "running")
            .map(|c| positive(c.size_rw))
            .sum(),
    }
}

fn volumes(df: &wire::Df) -> Size {
    let volumes = df.volumes.as_deref().unwrap_or_default();
    let usage = |volume: &wire::DfVolume| {
        volume
            .usage_data
            .as_ref()
            .map_or((0, 0), |usage| (usage.ref_count, positive(usage.size)))
    };
    Size {
        count: count(volumes),
        total: volumes.iter().map(|v| usage(v).1).sum(),
        reclaimable: volumes
            .iter()
            .map(usage)
            .filter(|(refs, _)| *refs == 0)
            .map(|(_, size)| size)
            .sum(),
    }
}

fn build_cache(df: &wire::Df) -> Size {
    let records = df.build_cache.as_deref().unwrap_or_default();
    Size {
        count: count(records),
        total: records
            .iter()
            .filter(|r| !r.shared)
            .map(|r| positive(r.size))
            .sum(),
        reclaimable: records
            .iter()
            .filter(|r| !r.shared && !r.in_use)
            .map(|r| positive(r.size))
            .sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(cpu_total: u64, system: u64) -> Sample {
        Sample {
            cpu_total,
            system,
            cpus: 4,
            memory: 100,
            memory_limit: 1000,
        }
    }

    #[test]
    fn cpu_needs_two_readings() {
        let first = sample(1_000, 10_000);
        assert_eq!(Usage::between(None, &first).cpu, None);
        let second = sample(1_500, 12_000);
        let usage = Usage::between(Some(&first), &second);
        assert!((usage.cpu.unwrap() - 100.0).abs() < 1e-9);
        assert_eq!((usage.memory, usage.memory_limit), (100, 1000));
    }

    #[test]
    fn counters_that_go_back_or_stand_still_give_no_cpu() {
        let first = sample(1_000, 10_000);
        assert_eq!(Usage::between(Some(&first), &sample(500, 12_000)).cpu, None);
        assert_eq!(Usage::between(Some(&first), &first).cpu, None);
    }

    #[test]
    fn cpus_come_from_the_per_cpu_list_when_not_counted() {
        let stats: wire::Stats = serde_json::from_str(
            r#"{"cpu_stats":{"cpu_usage":{"total_usage":5,"percpu_usage":[1,2,3]},
                "system_cpu_usage":9},"memory_stats":{"usage":300,"limit":900,
                "stats":{"total_inactive_file":100}}}"#,
        )
        .unwrap();
        let sample = Sample::from_stats(&stats);
        assert_eq!(sample.cpus, 3);
        assert_eq!(sample.memory, 200);
        assert_eq!(Sample::from_stats(&wire::Stats::default()).cpus, 1);
    }
}
