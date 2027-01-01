use flatbuffers::{FlatBufferBuilder, WIPOffset};
use kira_wire::gitwire_generated::gitwire as wire;
use kira_wire::porcelain::{DecorationRef, DecorationRefKind};

use super::PackedChunk;

/// `chunk` as a `PackedCommitChunk` frame. Fields are written in the order the reference writes
/// them, so that the bytes are equal.
pub fn encode_chunk_frame(chunk: &PackedChunk) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(estimate(chunk));

    // Leaf tables first: each row's refs, the row, then the list of rows.
    let rows: Vec<_> = chunk
        .decorations
        .iter()
        .map(|(row, refs)| {
            let refs: Vec<_> = refs.iter().map(|r| decoration(&mut b, r)).collect();
            let refs = b.create_vector(&refs);
            let mut table = wire::RowDecorationsBuilder::new(&mut b);
            table.add_row(*row);
            table.add_refs(refs);
            table.finish()
        })
        .collect();
    let decorations = b.create_vector(&rows);

    let strings: Vec<_> = chunk
        .dictionary
        .iter()
        .map(|text| b.create_string(text))
        .collect();
    let dictionary = b.create_vector(&strings);

    // Every column is written even when empty: TypeScript reads an omitted required field as an
    // error.
    let shas = b.create_vector(&chunk.shas);
    let parent_offsets = column(&mut b, &chunk.parent_offsets);
    let parent_shas = b.create_vector(&chunk.parent_shas);
    let identity_ids = column(&mut b, &chunk.identity_ids);
    let times = column(&mut b, &chunk.times);
    let subject_bytes = b.create_vector(&chunk.subject_bytes);
    let subject_offsets = column(&mut b, &chunk.subject_offsets);

    let mut table = wire::PackedCommitChunkBuilder::new(&mut b);
    table.add_from(chunk.from);
    table.add_to(chunk.to);
    table.add_sha_width_bytes(chunk.sha_width_bytes);
    table.add_shas(shas);
    table.add_parent_offsets(parent_offsets);
    table.add_parent_shas(parent_shas);
    table.add_identity_ids(identity_ids);
    table.add_times(times);
    table.add_subject_bytes(subject_bytes);
    table.add_subject_offsets(subject_offsets);
    table.add_dictionary_base(chunk.dictionary_base);
    table.add_dictionary(dictionary);
    table.add_decorations(decorations);
    let payload = table.finish().as_union_value();

    let mut frame = wire::FrameBuilder::new(&mut b);
    frame.add_payload_type(wire::Payload::PackedCommitChunk);
    frame.add_payload(payload);
    let frame = frame.finish();
    wire::finish_frame_buffer(&mut b, frame);
    b.finished_data().to_vec()
}

fn estimate(chunk: &PackedChunk) -> usize {
    let raw = chunk.shas.len()
        + chunk.parent_shas.len()
        + chunk.subject_bytes.len()
        + 4 * (chunk.parent_offsets.len()
            + chunk.identity_ids.len()
            + chunk.times.len()
            + chunk.subject_offsets.len());
    raw + raw / 8 + 512
}

fn decoration<'a>(
    b: &mut FlatBufferBuilder<'a>,
    r: &DecorationRef,
) -> WIPOffset<wire::DecorationRef<'a>> {
    let kind = b.create_string(&r.kind.0);
    let (name, is_head) = if r.kind == DecorationRefKind::BRANCH {
        (Some(b.create_string(&r.name)), r.is_head)
    } else if r.kind == DecorationRefKind::REMOTE_BRANCH || r.kind == DecorationRefKind::TAG {
        (Some(b.create_string(&r.name)), false)
    } else if r.kind == DecorationRefKind::STASH {
        // The schema has no numeric slot: the index travels as decimal text.
        (Some(b.create_string(&r.index.to_string())), false)
    } else {
        (None, false)
    };
    let mut table = wire::DecorationRefBuilder::new(b);
    table.add_kind(kind);
    if let Some(name) = name {
        table.add_name(name);
    }
    table.add_is_head(is_head);
    table.finish()
}

/// A `u32` column as little-endian bytes, as TypeScript's typed arrays read it.
fn column<'a>(
    b: &mut FlatBufferBuilder<'a>,
    values: &[u32],
) -> WIPOffset<flatbuffers::Vector<'a, u8>> {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    b.create_vector(&bytes)
}
