use rtm_windows_gpu::instance::{busy, luid};

const ONE: &str = "pid_4_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D";
const TWO: &str = "pid_8_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D";
const COPY: &str = "pid_4_luid_0x00000000_0x0000D1E2_phys_0_eng_1_engtype_Copy";
const OTHER: &str = "pid_4_luid_0x00000001_0x00000002_phys_0_eng_0_engtype_3D";

#[test]
fn reads_the_adapter_of_an_instance() {
    assert_eq!(luid(ONE), Some(0xD1E2));
    assert_eq!(luid(OTHER), Some(0x1_0000_0002));
    assert_eq!(luid("luid_0x00000000_0x0000D1E2_phys_0"), Some(0xD1E2));
    assert_eq!(luid("_Total"), None);
}

#[test]
fn adds_processes_and_takes_the_busiest_engine() {
    let busy = busy([(ONE, 30.0), (TWO, 25.0), (COPY, 40.0), (OTHER, 130.0)]);
    assert_eq!(busy[&0xD1E2], 55.0);
    assert_eq!(busy[&0x1_0000_0002], 100.0);
}
