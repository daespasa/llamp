pub fn pack(bytes: &[u8]) -> Vec<u8> {
    zstd::bulk::compress(bytes, 1).expect("in-memory zstd page")
}
pub fn unpack(page: &[u8]) -> Vec<u8> {
    let size = zstd::zstd_safe::get_frame_content_size(page)
        .expect("internal frame")
        .expect("known page size");
    zstd::bulk::decompress(page, size as usize).expect("in-memory zstd page")
}
