//! Local volume capacity, independent of physical disk activity and temperature.
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::core::PCWSTR;

const DRIVE_FIXED: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct DiskSpace {
    pub drive: char,
    pub total: u64,
    pub free: u64,
}

impl DiskSpace {
    pub fn used(self) -> u64 {
        self.total - self.free
    }

    pub fn usage(self) -> i32 {
        (self.used() as f64 * 100.0 / self.total as f64).round() as i32
    }
}

pub fn sample() -> Vec<DiskSpace> {
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|letter| mask & (1 << (letter - b'A')) != 0)
        .filter_map(|letter| {
            let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
            let path = PCWSTR(root.as_ptr());
            let (mut free, mut total) = (0, 0);
            unsafe {
                if GetDriveTypeW(path) != DRIVE_FIXED {
                    return None;
                }
                // Both counts refer to the caller's quota, if one applies.
                GetDiskFreeSpaceExW(path, Some(&mut free), Some(&mut total), None).ok()?;
            }
            (total > 0 && free <= total).then_some(DiskSpace {
                drive: letter as char,
                total,
                free,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_drive_has_valid_capacity() {
        let volumes = sample();
        let system = crate::win::system_dir()
            .to_string_lossy()
            .chars()
            .next()
            .unwrap();
        assert!(
            volumes
                .iter()
                .any(|v| v.drive.eq_ignore_ascii_case(&system))
        );
        for volume in volumes {
            println!("{volume:?}");
            assert!(volume.total > 0);
            assert_eq!(volume.used() + volume.free, volume.total);
            assert!((0..=100).contains(&volume.usage()));
        }
    }
}
