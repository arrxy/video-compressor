use std::process::Command;

#[test]
fn roundtrip_is_bit_exact_with_default_outputs_and_spaces() {
    let dir = std::env::temp_dir().join("vcomp test dir"); // space on purpose
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let orig = dir.join("my file.bin");
    // pseudo-random but deterministic payload
    let data: Vec<u8> = (0u32..200_000)
        .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
        .collect();
    std::fs::write(&orig, &data).unwrap();
    let bin = env!("CARGO_BIN_EXE_vcomp");

    // compress:max with no output -> "my file.bin.vcz" next to input
    assert!(Command::new(bin).arg("compress:max").arg(&orig).status().unwrap().success());
    let vcz = dir.join("my file.bin.vcz");
    assert!(vcz.exists());

    // decompress with no output -> strips .vcz, restores original in place
    std::fs::remove_file(&orig).unwrap();
    assert!(Command::new(bin).arg("decompress").arg(&vcz).status().unwrap().success());
    assert_eq!(data, std::fs::read(&orig).unwrap());
}
