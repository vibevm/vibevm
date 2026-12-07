#![forbid(unsafe_code)]

use std::fs;
use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use vibe_exe_runner_kit::macho::{CPU_TYPE_ARM64, CPU_TYPE_X86_64, MH_MAGIC_64};
use vibe_exe_runner_kit::{
    BinaryFormat, ResolvedIcon, RunnerSpec, SLOT_SIZE, SUBSYSTEM_WINDOWS_CUI,
    SUBSYSTEM_WINDOWS_GUI, build_runner_binary, compute_pe_checksum, extract_macos_app_icns,
    extract_pe_icon, icns_from_png, icon_bundle_from_ico, icon_bundle_from_png, inspect_binary,
    patch_pe, read_pe_subsystem, render_app_info_plist, resolve_icon, sign_macho_adhoc,
    verify_macho_adhoc_structure,
};

fn sample_png_bytes(r: u8, g: u8, b: u8) -> Vec<u8> {
    let img = RgbaImage::from_pixel(32, 32, Rgba([r, g, b, 255]));
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .expect("encode sample png");
    out
}

/// Build a minimal valid PE32+ executable with a `.text` section and an optional
/// 64 KiB unpatched `VIBE_EXERUN_TMPL` slot plus a dummy `SECURITY` directory.
fn synthetic_pe64(with_slot: bool, with_security_dir: bool) -> Vec<u8> {
    let pe_off = 0x80usize;
    let coff_off = pe_off + 4;
    let opt_off = coff_off + 20;
    let opt_size = 240usize; // Standard PE32+ OptionalHeader with 16 DataDirectories
    let sec_table_off = opt_off + opt_size;
    let size_of_headers = 0x400usize;
    let text_raw_off = 0x400usize;
    let text_raw_size = if with_slot { SLOT_SIZE + 0x400 } else { 0x400 };
    let total_size = text_raw_off + text_raw_size;

    let mut pe = vec![0u8; total_size];
    pe[0..2].copy_from_slice(b"MZ");
    pe[0x3C..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
    pe[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");

    // COFF header
    pe[coff_off..coff_off + 2].copy_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    pe[coff_off + 2..coff_off + 4].copy_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    pe[coff_off + 16..coff_off + 18].copy_from_slice(&(opt_size as u16).to_le_bytes());
    pe[coff_off + 18..coff_off + 20].copy_from_slice(&0x0022u16.to_le_bytes());

    // OptionalHeader (PE32+)
    pe[opt_off..opt_off + 2].copy_from_slice(&0x020Bu16.to_le_bytes());
    pe[opt_off + 32..opt_off + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // SectionAlignment
    pe[opt_off + 36..opt_off + 40].copy_from_slice(&0x200u32.to_le_bytes()); // FileAlignment
    let img_size = (0x1000 + text_raw_size + 0xFFF) & !0xFFF;
    pe[opt_off + 56..opt_off + 60].copy_from_slice(&(img_size as u32).to_le_bytes()); // SizeOfImage
    pe[opt_off + 60..opt_off + 64].copy_from_slice(&(size_of_headers as u32).to_le_bytes());
    pe[opt_off + 68..opt_off + 70].copy_from_slice(&SUBSYSTEM_WINDOWS_CUI.to_le_bytes());
    pe[opt_off + 108..opt_off + 112].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes

    // .text section header
    pe[sec_table_off..sec_table_off + 8].copy_from_slice(b".text\0\0\0");
    pe[sec_table_off + 8..sec_table_off + 12]
        .copy_from_slice(&(text_raw_size as u32).to_le_bytes());
    pe[sec_table_off + 12..sec_table_off + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[sec_table_off + 16..sec_table_off + 20]
        .copy_from_slice(&(text_raw_size as u32).to_le_bytes());
    pe[sec_table_off + 20..sec_table_off + 24]
        .copy_from_slice(&(text_raw_off as u32).to_le_bytes());
    pe[sec_table_off + 36..sec_table_off + 40].copy_from_slice(&0x6000_0020u32.to_le_bytes());

    if with_slot {
        let slot_off = text_raw_off + 0x100;
        pe[slot_off..slot_off + 16].copy_from_slice(b"VIBE_EXERUN_TMPL");
    }

    if with_security_dir {
        let cert_off = pe.len() as u32;
        pe.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02, 0x03, 0x04]);
        let dir4 = opt_off + 112 + 4 * 8;
        pe[dir4..dir4 + 4].copy_from_slice(&cert_off.to_le_bytes());
        pe[dir4 + 4..dir4 + 8].copy_from_slice(&8u32.to_le_bytes());
    }

    pe
}

/// Build a minimal valid 64-bit Mach-O executable with `__TEXT` + `__LINKEDIT`
/// spanning multiple 4096-byte pages so page-hash verification is thoroughly tested.
fn synthetic_macho64(cputype: u32, with_existing_sig: bool) -> Vec<u8> {
    let vm_page: u64 = if cputype == CPU_TYPE_ARM64 {
        16384
    } else {
        4096
    };
    let text_size: usize = 16384; // 4 x 4096B code pages
    let linkedit_off: usize = text_size;
    let linkedit_body: usize = 2048;
    let mut bin = vec![0u8; text_size + linkedit_body];

    // Fill deterministic non-zero payload across pages
    for (idx, byte) in bin.iter_mut().enumerate().skip(0x200) {
        *byte = ((idx * 31) & 0xFF) as u8;
    }

    let ncmds: u32 = if with_existing_sig { 3 } else { 2 };
    let sizeofcmds: u32 = 72 + 72 + if with_existing_sig { 16 } else { 0 };

    bin[0..4].copy_from_slice(&MH_MAGIC_64.to_le_bytes());
    bin[4..8].copy_from_slice(&cputype.to_le_bytes());
    bin[12..16].copy_from_slice(&2u32.to_le_bytes()); // MH_EXECUTE
    bin[16..20].copy_from_slice(&ncmds.to_le_bytes());
    bin[20..24].copy_from_slice(&sizeofcmds.to_le_bytes());

    // LC_SEGMENT_64 __TEXT at offset 32
    let mut pos = 32usize;
    bin[pos..pos + 4].copy_from_slice(&0x19u32.to_le_bytes());
    bin[pos + 4..pos + 8].copy_from_slice(&72u32.to_le_bytes());
    bin[pos + 8..pos + 14].copy_from_slice(b"__TEXT");
    bin[pos + 24..pos + 32].copy_from_slice(&0x1_0000_0000u64.to_le_bytes());
    bin[pos + 32..pos + 40].copy_from_slice(&(text_size as u64).to_le_bytes());
    bin[pos + 40..pos + 48].copy_from_slice(&0u64.to_le_bytes());
    bin[pos + 48..pos + 56].copy_from_slice(&(text_size as u64).to_le_bytes());

    // LC_SEGMENT_64 __LINKEDIT at offset 104
    pos += 72;
    bin[pos..pos + 4].copy_from_slice(&0x19u32.to_le_bytes());
    bin[pos + 4..pos + 8].copy_from_slice(&72u32.to_le_bytes());
    bin[pos + 8..pos + 18].copy_from_slice(b"__LINKEDIT");
    bin[pos + 24..pos + 32].copy_from_slice(&(0x1_0000_0000u64 + text_size as u64).to_le_bytes());
    bin[pos + 32..pos + 40].copy_from_slice(&vm_page.to_le_bytes());
    bin[pos + 40..pos + 48].copy_from_slice(&(linkedit_off as u64).to_le_bytes());
    bin[pos + 48..pos + 56].copy_from_slice(&(linkedit_body as u64).to_le_bytes());

    if with_existing_sig {
        pos += 72;
        let fake_sig_off = bin.len() as u32;
        bin.extend_from_slice(&[0xAAu8; 64]);
        bin[pos..pos + 4].copy_from_slice(&0x1Du32.to_le_bytes());
        bin[pos + 4..pos + 8].copy_from_slice(&16u32.to_le_bytes());
        bin[pos + 8..pos + 12].copy_from_slice(&fake_sig_off.to_le_bytes());
        bin[pos + 12..pos + 16].copy_from_slice(&64u32.to_le_bytes());
    }

    bin
}

#[test]
fn pe_patch_embeds_png_icon_flips_subsystem_recomputes_checksum_and_clones_back() {
    let base_pe = synthetic_pe64(true, true);
    assert_eq!(
        read_pe_subsystem(&base_pe).expect("read cui"),
        Some(SUBSYSTEM_WINDOWS_CUI)
    );
    assert_eq!(extract_pe_icon(&base_pe).expect("no icon yet"), None);

    let png = sample_png_bytes(0x20, 0x80, 0xE0);
    let bundle = icon_bundle_from_png(&png).expect("png -> icon bundle");
    assert_eq!(bundle.frames.len(), 4);
    assert_eq!(bundle.frames[0].width, 16);
    assert_eq!(bundle.frames[1].width, 32);
    assert_eq!(bundle.frames[2].width, 48);
    assert_eq!(bundle.frames[3].width, 0); // 256px

    // Build full PE launcher via build_runner_binary (slot + GUI subsystem + icon + checksum)
    let mut spec = RunnerSpec::new("C:\\Apps\\demo.exe");
    spec.gui = true;
    let built = build_runner_binary(&base_pe, &spec, &ResolvedIcon::Png(png), "org.vibevm.pe")
        .expect("build PE launcher");

    // Verify subsystem flipped to GUI (2)
    assert_eq!(
        read_pe_subsystem(&built).expect("read gui"),
        Some(SUBSYSTEM_WINDOWS_GUI)
    );

    // Verify DataDirectory[4] (SECURITY) was zeroed
    let opt_off = 0x80 + 4 + 20;
    let dir4 = opt_off + 112 + 4 * 8;
    assert_eq!(&built[dir4..dir4 + 8], &[0u8; 8]);

    // Verify PE CheckSum matches CheckSumMappedFile
    let checksum_off = opt_off + 64;
    let stored_checksum = u32::from_le_bytes([
        built[checksum_off],
        built[checksum_off + 1],
        built[checksum_off + 2],
        built[checksum_off + 3],
    ]);
    assert_eq!(stored_checksum, compute_pe_checksum(&built, checksum_off));

    // Verify icon clones back identically from the patched PE
    let cloned = extract_pe_icon(&built)
        .expect("extract cloned icon")
        .expect("icon must exist");
    assert_eq!(cloned, bundle);

    // Verify inspect_binary reports Pe + GUI subsystem + embedded icon + exact spec
    let inspected = inspect_binary(&built).expect("inspect patched PE");
    assert_eq!(inspected.format, BinaryFormat::Pe);
    assert_eq!(inspected.pe_subsystem, Some(SUBSYSTEM_WINDOWS_GUI));
    assert!(inspected.has_embedded_icon);
    assert_eq!(inspected.spec, spec);

    // Verify re-patching replaces trailing .rsrc in place (section count stays 2) and flips back to CUI
    let alt_png = sample_png_bytes(0xE0, 0x30, 0x10);
    let alt_bundle = icon_bundle_from_png(&alt_png).expect("alt icon");
    let repatched = patch_pe(&built, false, Some(&alt_bundle)).expect("repatch PE");
    assert_eq!(
        read_pe_subsystem(&repatched).expect("read cui after repatch"),
        Some(SUBSYSTEM_WINDOWS_CUI)
    );
    let num_sections = u16::from_le_bytes([repatched[0x80 + 6], repatched[0x80 + 7]]);
    assert_eq!(num_sections, 2);
    assert_eq!(
        extract_pe_icon(&repatched).expect("extract repatched"),
        Some(alt_bundle)
    );
}

#[test]
fn macho_adhoc_signer_signs_both_arm64_and_x64_and_verifies_every_page_hash() {
    for (label, cputype, existing_sig) in [
        ("arm64-fresh", CPU_TYPE_ARM64, false),
        ("arm64-resign", CPU_TYPE_ARM64, true),
        ("x86_64-fresh", CPU_TYPE_X86_64, false),
        ("x86_64-resign", CPU_TYPE_X86_64, true),
    ] {
        let raw = synthetic_macho64(cputype, existing_sig);
        assert!(
            !verify_macho_adhoc_structure(&raw).expect("verify unsigned"),
            "{label}: unsigned binary must not verify as signed"
        );

        let signed = sign_macho_adhoc(&raw, "org.vibevm.launcher.demo").expect("sign macho adhoc");
        assert!(
            verify_macho_adhoc_structure(&signed).expect("verify signed"),
            "{label}: freshly signed binary must pass full page-hash verification"
        );

        // Flip a byte in page 0, page 2, and final code page: every tamper must fail verification
        for tamper_off in [0x210usize, 0x2010, 0x4010] {
            let mut tampered = signed.clone();
            tampered[tamper_off] ^= 0x01;
            assert!(
                !verify_macho_adhoc_structure(&tampered).expect("verify tampered"),
                "{label}: byte flip at 0x{tamper_off:x} must invalidate signature"
            );
        }
    }
}

#[test]
fn icns_writer_and_app_bundle_icon_extractor_round_trip() {
    let png = sample_png_bytes(0x10, 0xC0, 0x60);
    let icns = icns_from_png(&png).expect("png -> icns");
    assert_eq!(&icns[0..4], b"icns");
    let total_len = u32::from_be_bytes([icns[4], icns[5], icns[6], icns[7]]) as usize;
    assert_eq!(total_len, icns.len());

    // Walk all 7 PNG chunks inside the ICNS container
    let mut found_tags = Vec::new();
    let mut pos = 8usize;
    while pos < icns.len() {
        let tag = [icns[pos], icns[pos + 1], icns[pos + 2], icns[pos + 3]];
        let chunk_len =
            u32::from_be_bytes([icns[pos + 4], icns[pos + 5], icns[pos + 6], icns[pos + 7]])
                as usize;
        let payload = &icns[pos + 8..pos + chunk_len];
        assert!(
            payload.starts_with(b"\x89PNG\r\n\x1a\n"),
            "chunk {tag:?} must carry a PNG payload"
        );
        found_tags.push(tag);
        pos += chunk_len;
    }
    assert_eq!(
        found_tags,
        vec![
            *b"icp4", *b"icp5", *b"icp6", *b"ic07", *b"ic08", *b"ic09", *b"ic10"
        ]
    );

    // Build a synthetic macOS .app bundle and extract via both bundle dir and nested MacOS binary path
    let dir = tempfile::tempdir().expect("tempdir");
    let app_dir = dir.path().join("Demo.app");
    let macos_dir = app_dir.join("Contents").join("MacOS");
    let resources_dir = app_dir.join("Contents").join("Resources");
    fs::create_dir_all(&macos_dir).expect("create MacOS");
    fs::create_dir_all(&resources_dir).expect("create Resources");

    let plist = render_app_info_plist(
        "Demo & Tool",
        "org.vibevm.demo",
        "Demo",
        Some("AppIcon"),
        "1.2.3",
    );
    fs::write(app_dir.join("Contents").join("Info.plist"), plist).expect("write Info.plist");
    fs::write(resources_dir.join("AppIcon.icns"), &icns).expect("write AppIcon.icns");
    let binary_inside_app = macos_dir.join("Demo");
    fs::write(&binary_inside_app, b"stub").expect("write dummy exe");

    assert_eq!(
        extract_macos_app_icns(&app_dir).expect("extract from .app dir"),
        Some(icns.clone())
    );
    assert_eq!(
        extract_macos_app_icns(&binary_inside_app).expect("extract from nested exe"),
        Some(icns)
    );
}

#[test]
fn icon_cascade_prefers_explicit_then_target_clone_then_stub_default() {
    let dir = tempfile::tempdir().expect("tempdir");
    let png = sample_png_bytes(0xAA, 0x55, 0xFF);
    let png_path = dir.path().join("explicit.png");
    let ico_path = dir.path().join("explicit.ico");
    let svg_path = dir.path().join("vector.svg");
    fs::write(&png_path, &png).expect("write explicit png");
    fs::write(&svg_path, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").expect("write svg");

    let target_bundle = icon_bundle_from_png(&sample_png_bytes(0x11, 0x22, 0x33)).expect("bundle");
    fs::write(&ico_path, target_bundle.to_ico_bytes()).expect("write explicit ico");

    let target_pe_bytes = patch_pe(&synthetic_pe64(false, false), false, Some(&target_bundle))
        .expect("patch target pe");
    let target_pe_path = dir.path().join("target-app.exe");
    fs::write(&target_pe_path, &target_pe_bytes).expect("write target pe");

    // Step 1: explicit .png beats target PE clone
    let step1_png =
        resolve_icon(Some(&png_path), Some(&target_pe_path)).expect("resolve explicit png");
    assert_eq!(step1_png, ResolvedIcon::Png(png));

    // Step 1 (explicit .ico)
    let step1_ico =
        resolve_icon(Some(&ico_path), Some(&target_pe_path)).expect("resolve explicit ico");
    let expected_ico =
        icon_bundle_from_ico(&fs::read(&ico_path).expect("read ico")).expect("parse ico");
    assert_eq!(step1_ico, ResolvedIcon::PeBundle(expected_ico));

    // Step 1 graceful .svg skip -> falls through to Step 2 (clone from target PE .exe)
    let step2_from_svg =
        resolve_icon(Some(&svg_path), Some(&target_pe_path)).expect("svg skips to target clone");
    assert_eq!(
        step2_from_svg,
        ResolvedIcon::PeBundle(target_bundle.clone())
    );

    // Step 2: no explicit icon -> clones from target PE .exe
    let step2_direct = resolve_icon(None, Some(&target_pe_path)).expect("clone from target pe");
    assert_eq!(step2_direct, ResolvedIcon::PeBundle(target_bundle));

    // Step 3: plain non-PE / non-.app target -> falls back to KeepStubDefault
    let plain_target = dir.path().join("plain-tool");
    fs::write(&plain_target, b"\x7fELFplain-binary").expect("write plain target");
    let step3 = resolve_icon(None, Some(&plain_target)).expect("fallback to stub default");
    assert_eq!(step3, ResolvedIcon::KeepStubDefault);
}
