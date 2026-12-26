//! BVH (Biovision Hierarchy) motion-capture parser and canonical bone retargeter.

use std::collections::HashSet;

use crate::quat_track::{quat_mul, quat_normalize};

/// Target skeleton naming convention for BVH joint retargeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BvhMap {
    /// Try exact canonical match first, then Mixamo, CMU, and SMPL maps, else keep original.
    Auto,
    /// CMU Graphics Lab BVH naming convention.
    Cmu,
    /// Adobe Mixamo BVH naming convention (strips optional `mixamorig:` prefix).
    Mixamo,
    /// SMPL joint naming convention.
    Smpl,
    /// Keep original BVH joint names unchanged.
    Raw,
}

/// Keyframed motion track for a single bone in a parsed BVH clip.
#[derive(Debug, Clone, PartialEq)]
pub struct BvhBoneTrack {
    /// Mapped bone name.
    pub bone: String,
    /// Sample timestamps in seconds (`frame_index * frame_time`).
    pub times: Vec<f32>,
    /// Normalized local `[x, y, z, w]` quaternions per frame.
    pub rotations: Vec<[f64; 4]>,
    /// Relative root positions `[x, y, z]` per frame (empty for non-root or rotation-only joints).
    pub positions: Vec<[f64; 3]>,
}

/// Parsed BVH motion-capture clip.
#[derive(Debug, Clone, PartialEq)]
pub struct BvhClip {
    /// Duration of one frame in seconds.
    pub frame_time: f64,
    /// Number of frames in the clip.
    pub frames: usize,
    /// Downward leg chain vertical extent from root `OFFSET`s (fallback `1.0` if degenerate).
    pub src_hip_height: f64,
    /// Per-bone animation tracks in hierarchy order (deduplicated by mapped bone name).
    pub tracks: Vec<BvhBoneTrack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Channel {
    Xpos,
    Ypos,
    Zpos,
    Xrot,
    Yrot,
    Zrot,
}

impl Channel {
    fn from_token(token: &str) -> Result<Self, String> {
        match token {
            "Xposition" => Ok(Self::Xpos),
            "Yposition" => Ok(Self::Ypos),
            "Zposition" => Ok(Self::Zpos),
            "Xrotation" => Ok(Self::Xrot),
            "Yrotation" => Ok(Self::Yrot),
            "Zrotation" => Ok(Self::Zrot),
            _ => Err(format!("bvh: unsupported channel '{token}'")),
        }
    }

    fn is_position(self) -> bool {
        matches!(self, Self::Xpos | Self::Ypos | Self::Zpos)
    }
}

#[derive(Debug, Clone)]
struct JointNode {
    name: String,
    offset: [f64; 3],
    channels: Vec<Channel>,
    children: Vec<JointNode>,
    end_site_offsets: Vec<[f64; 3]>,
}

#[derive(Debug, Clone)]
struct FlattenedJoint {
    mapped_name: String,
    is_root: bool,
    has_pos: bool,
    channel_offset: usize,
    channels: Vec<Channel>,
    keep_track: bool,
}

/// Parses BVH motion-capture text into canonical Z-up or raw bone tracks.
pub fn parse_bvh(text: &str, map: BvhMap, yup: bool, pos_scale: f64) -> Result<BvhClip, String> {
    if !pos_scale.is_finite() || pos_scale <= 0.0 {
        return Err("bvh: pos_scale must be finite and > 0".to_string());
    }
    if text.trim().is_empty() {
        return Err("bvh: empty input".to_string());
    }

    let lines: Vec<&str> = text.lines().collect();
    let mut cursor = 0usize;

    skip_blank_lines(&lines, &mut cursor);
    if cursor >= lines.len() || lines[cursor].trim() != "HIERARCHY" {
        return Err("bvh: expected HIERARCHY header".to_string());
    }
    cursor += 1;

    skip_blank_lines(&lines, &mut cursor);
    if cursor >= lines.len() {
        return Err("bvh: missing ROOT joint in HIERARCHY".to_string());
    }

    let root = parse_joint_block(&lines, &mut cursor, true)?;

    skip_blank_lines(&lines, &mut cursor);
    if cursor >= lines.len() || lines[cursor].trim() != "MOTION" {
        return Err("bvh: missing MOTION section".to_string());
    }
    cursor += 1;

    let frames = parse_frames_line(&lines, &mut cursor)?;
    let frame_time = parse_frame_time_line(&lines, &mut cursor)?;

    let vertical_axis = if yup { 1 } else { 2 };
    let src_hip_height = compute_hip_height(&root, vertical_axis);

    let mut flattened = Vec::new();
    let mut seen_bones = HashSet::new();
    let mut total_channels = 0usize;
    flatten_joints(
        &root,
        true,
        map,
        &mut seen_bones,
        &mut total_channels,
        &mut flattened,
    );

    if total_channels == 0 {
        return Err("bvh: hierarchy has no channels".to_string());
    }

    let mut frame_rows = Vec::with_capacity(frames);
    for frame_idx in 0..frames {
        skip_blank_lines(&lines, &mut cursor);
        if cursor >= lines.len() {
            return Err(format!(
                "bvh: expected {frames} frame rows, found {frame_idx}"
            ));
        }
        let line = lines[cursor];
        cursor += 1;

        let mut values = Vec::with_capacity(total_channels);
        for tok in line.split_whitespace().take(total_channels) {
            let val: f64 = tok.parse().map_err(|_| {
                format!("bvh: invalid float '{tok}' on frame {frame_idx}")
            })?;
            if !val.is_finite() {
                return Err(format!("bvh: non-finite value on frame {frame_idx}"));
            }
            values.push(val);
        }
        if values.len() < total_channels {
            return Err(format!(
                "bvh: frame {frame_idx} has {} values, expected at least {total_channels}",
                values.len()
            ));
        }
        frame_rows.push(values);
    }

    let times: Vec<f32> = (0..frames)
        .map(|i| (i as f64 * frame_time) as f32)
        .collect();

    let mut tracks = Vec::new();
    for joint in flattened {
        if !joint.keep_track {
            continue;
        }
        let mut rotations = Vec::with_capacity(frames);
        let mut positions = if joint.is_root && joint.has_pos {
            Vec::with_capacity(frames)
        } else {
            Vec::new()
        };

        let mut frame0_pos = [0.0; 3];
        for (frame_idx, row) in frame_rows.iter().enumerate() {
            let mut q = [0.0, 0.0, 0.0, 1.0];
            let mut raw_pos = [0.0, 0.0, 0.0];

            for (ch_idx, ch) in joint.channels.iter().enumerate() {
                let val = row[joint.channel_offset + ch_idx];
                match ch {
                    Channel::Xpos => raw_pos[0] = val,
                    Channel::Ypos => raw_pos[1] = val,
                    Channel::Zpos => raw_pos[2] = val,
                    Channel::Xrot => q = quat_mul(q, axis_quat(0, val)),
                    Channel::Yrot => q = quat_mul(q, axis_quat(1, val)),
                    Channel::Zrot => q = quat_mul(q, axis_quat(2, val)),
                }
            }

            if yup {
                q = [q[0], -q[2], q[1], q[3]];
            }
            rotations.push(quat_normalize(q));

            if joint.is_root && joint.has_pos {
                if frame_idx == 0 {
                    frame0_pos = raw_pos;
                }
                let mut rel = [
                    raw_pos[0] - frame0_pos[0],
                    raw_pos[1] - frame0_pos[1],
                    raw_pos[2] - frame0_pos[2],
                ];
                if yup {
                    rel = [rel[0], -rel[2], rel[1]];
                }
                positions.push([
                    rel[0] * pos_scale,
                    rel[1] * pos_scale,
                    rel[2] * pos_scale,
                ]);
            }
        }

        tracks.push(BvhBoneTrack {
            bone: joint.mapped_name,
            times: times.clone(),
            rotations,
            positions,
        });
    }

    Ok(BvhClip {
        frame_time,
        frames,
        src_hip_height,
        tracks,
    })
}

fn skip_blank_lines(lines: &[&str], cursor: &mut usize) {
    while *cursor < lines.len() && lines[*cursor].trim().is_empty() {
        *cursor += 1;
    }
}

fn parse_joint_block(lines: &[&str], cursor: &mut usize, is_root: bool) -> Result<JointNode, String> {
    skip_blank_lines(lines, cursor);
    if *cursor >= lines.len() {
        return Err("bvh: unexpected end of hierarchy".to_string());
    }

    let header = lines[*cursor].trim();
    let keyword = if is_root { "ROOT" } else { "JOINT" };
    let rest = header
        .strip_prefix(keyword)
        .filter(|s| s.starts_with(char::is_whitespace))
        .ok_or_else(|| format!("bvh: expected {keyword}, found '{header}'"))?;
    let (name_part, open_on_header) = split_trailing_open_brace(rest.trim());
    if name_part.is_empty() {
        return Err(format!("bvh: missing joint name after {keyword}"));
    }
    let name = name_part.to_string();
    *cursor += 1;

    if !open_on_header {
        expect_open_brace(lines, cursor)?;
    }

    let mut offset = None;
    let mut channels = Vec::new();
    let mut children = Vec::new();
    let mut end_site_offsets = Vec::new();

    loop {
        skip_blank_lines(lines, cursor);
        if *cursor >= lines.len() {
            return Err(format!("bvh: unclosed block for joint '{name}'"));
        }
        let line = lines[*cursor].trim();
        if line == "}" {
            *cursor += 1;
            break;
        }
        if line.starts_with("OFFSET") {
            offset = Some(parse_offset_line(line)?);
            *cursor += 1;
        } else if line.starts_with("CHANNELS") {
            channels = parse_channels_line(line)?;
            *cursor += 1;
        } else if line.starts_with("JOINT") {
            children.push(parse_joint_block(lines, cursor, false)?);
        } else if is_end_site_header(line) {
            end_site_offsets.push(parse_end_site_block(lines, cursor)?);
        } else {
            return Err(format!("bvh: unexpected line '{line}' in joint '{name}'"));
        }
    }

    let offset = offset.ok_or_else(|| format!("bvh: missing OFFSET in joint '{name}'"))?;
    Ok(JointNode {
        name,
        offset,
        channels,
        children,
        end_site_offsets,
    })
}

fn split_trailing_open_brace(s: &str) -> (&str, bool) {
    if let Some(stripped) = s.strip_suffix('{') {
        (stripped.trim_end(), true)
    } else {
        (s, false)
    }
}

fn expect_open_brace(lines: &[&str], cursor: &mut usize) -> Result<(), String> {
    skip_blank_lines(lines, cursor);
    if *cursor >= lines.len() || lines[*cursor].trim() != "{" {
        return Err("bvh: expected '{'".to_string());
    }
    *cursor += 1;
    Ok(())
}

fn is_end_site_header(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    matches!(
        (parts.next(), parts.next()),
        (Some("End"), Some("Site") | Some("Site{"))
    )
}

fn parse_end_site_block(lines: &[&str], cursor: &mut usize) -> Result<[f64; 3], String> {
    let line = lines[*cursor].trim();
    let (_, open_on_header) = split_trailing_open_brace(line);
    *cursor += 1;

    if !open_on_header {
        expect_open_brace(lines, cursor)?;
    }

    let mut offset = None;
    loop {
        skip_blank_lines(lines, cursor);
        if *cursor >= lines.len() {
            return Err("bvh: unclosed End Site block".to_string());
        }
        let inner = lines[*cursor].trim();
        if inner == "}" {
            *cursor += 1;
            break;
        }
        if inner.starts_with("OFFSET") {
            offset = Some(parse_offset_line(inner)?);
            *cursor += 1;
        } else {
            return Err(format!("bvh: unexpected line '{inner}' in End Site"));
        }
    }

    offset.ok_or_else(|| "bvh: missing OFFSET in End Site".to_string())
}

fn parse_offset_line(line: &str) -> Result<[f64; 3], String> {
    let mut parts = line.split_whitespace();
    if parts.next() != Some("OFFSET") {
        return Err(format!("bvh: expected OFFSET, found '{line}'"));
    }
    let mut out = [0.0; 3];
    for slot in &mut out {
        let tok = parts
            .next()
            .ok_or_else(|| format!("bvh: truncated OFFSET '{line}'"))?;
        let val: f64 = tok
            .parse()
            .map_err(|_| format!("bvh: invalid OFFSET float '{tok}'"))?;
        if !val.is_finite() {
            return Err("bvh: non-finite OFFSET value".to_string());
        }
        *slot = val;
    }
    if parts.next().is_some() {
        return Err(format!("bvh: extra tokens in OFFSET '{line}'"));
    }
    Ok(out)
}

fn parse_channels_line(line: &str) -> Result<Vec<Channel>, String> {
    let mut parts = line.split_whitespace();
    if parts.next() != Some("CHANNELS") {
        return Err(format!("bvh: expected CHANNELS, found '{line}'"));
    }
    let count_tok = parts
        .next()
        .ok_or_else(|| format!("bvh: missing channel count in '{line}'"))?;
    let count: usize = count_tok
        .parse()
        .map_err(|_| format!("bvh: invalid channel count '{count_tok}'"))?;
    let names: Vec<&str> = parts.collect();
    if names.len() != count {
        return Err(format!(
            "bvh: CHANNELS count {count} does not match {} listed channels",
            names.len()
        ));
    }
    names.into_iter().map(Channel::from_token).collect()
}

fn parse_frames_line(lines: &[&str], cursor: &mut usize) -> Result<usize, String> {
    skip_blank_lines(lines, cursor);
    if *cursor >= lines.len() {
        return Err("bvh: missing Frames line".to_string());
    }
    let line = lines[*cursor].trim();
    *cursor += 1;
    let val_str = line
        .strip_prefix("Frames:")
        .ok_or_else(|| format!("bvh: expected 'Frames:', found '{line}'"))?
        .trim();
    val_str
        .parse::<usize>()
        .map_err(|_| format!("bvh: invalid Frames count '{val_str}'"))
}

fn parse_frame_time_line(lines: &[&str], cursor: &mut usize) -> Result<f64, String> {
    skip_blank_lines(lines, cursor);
    if *cursor >= lines.len() {
        return Err("bvh: missing Frame Time line".to_string());
    }
    let line = lines[*cursor].trim();
    *cursor += 1;
    let val_str = line
        .strip_prefix("Frame Time:")
        .ok_or_else(|| format!("bvh: expected 'Frame Time:', found '{line}'"))?
        .trim();
    let ft: f64 = val_str
        .parse()
        .map_err(|_| format!("bvh: invalid Frame Time '{val_str}'"))?;
    if !ft.is_finite() || ft <= 0.0 {
        return Err("bvh: frame_time must be finite and > 0".to_string());
    }
    Ok(ft)
}

fn compute_hip_height(root: &JointNode, axis: usize) -> f64 {
    fn walk(node: &JointNode, rel_v: f64, axis: usize, min_v: &mut f64) {
        for end_off in &node.end_site_offsets {
            *min_v = min_v.min(rel_v + end_off[axis]);
        }
        for child in &node.children {
            let child_v = rel_v + child.offset[axis];
            *min_v = min_v.min(child_v);
            walk(child, child_v, axis, min_v);
        }
    }

    let mut min_v = 0.0_f64;
    walk(root, 0.0, axis, &mut min_v);
    let extent = -min_v;
    if extent.is_finite() && extent > 1e-6 {
        extent
    } else {
        1.0
    }
}

fn flatten_joints(
    node: &JointNode,
    is_root: bool,
    map: BvhMap,
    seen_bones: &mut HashSet<String>,
    total_channels: &mut usize,
    out: &mut Vec<FlattenedJoint>,
) {
    let mapped_name = map_bone_name(&node.name, map);
    let keep_track = seen_bones.insert(mapped_name.clone());
    let has_pos = node.channels.iter().any(|c| c.is_position());
    let channel_offset = *total_channels;
    *total_channels += node.channels.len();

    out.push(FlattenedJoint {
        mapped_name,
        is_root,
        has_pos,
        channel_offset,
        channels: node.channels.clone(),
        keep_track,
    });

    for child in &node.children {
        flatten_joints(child, false, map, seen_bones, total_channels, out);
    }
}

fn axis_quat(axis: usize, deg: f64) -> [f64; 4] {
    let (s, c) = (deg.to_radians() * 0.5).sin_cos();
    match axis {
        0 => [s, 0.0, 0.0, c],
        1 => [0.0, s, 0.0, c],
        _ => [0.0, 0.0, s, c],
    }
}

fn strip_mixamorig_prefix(name: &str) -> &str {
    const PREFIX: &str = "mixamorig:";
    if name.len() >= PREFIX.len() && name[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        &name[PREFIX.len()..]
    } else {
        name
    }
}

fn map_canonical(lower: &str) -> Option<&'static str> {
    match lower {
        "pelvis" => Some("pelvis"),
        "spine" => Some("spine"),
        "chest" => Some("chest"),
        "neck" => Some("neck"),
        "head" => Some("head"),
        "thigh_l" => Some("thigh_l"),
        "shin_l" => Some("shin_l"),
        "foot_l" => Some("foot_l"),
        "thigh_r" => Some("thigh_r"),
        "shin_r" => Some("shin_r"),
        "foot_r" => Some("foot_r"),
        "upper_arm_l" => Some("upper_arm_l"),
        "forearm_l" => Some("forearm_l"),
        "hand_l" => Some("hand_l"),
        "upper_arm_r" => Some("upper_arm_r"),
        "forearm_r" => Some("forearm_r"),
        "hand_r" => Some("hand_r"),
        _ => None,
    }
}

fn map_mixamo(lower: &str) -> Option<&'static str> {
    match lower {
        "hips" => Some("pelvis"),
        "spine" | "spine1" => Some("spine"),
        "spine2" => Some("chest"),
        "neck" => Some("neck"),
        "head" => Some("head"),
        "leftupleg" => Some("thigh_l"),
        "leftleg" => Some("shin_l"),
        "leftfoot" => Some("foot_l"),
        "rightupleg" => Some("thigh_r"),
        "rightleg" => Some("shin_r"),
        "rightfoot" => Some("foot_r"),
        "leftarm" => Some("upper_arm_l"),
        "leftforearm" => Some("forearm_l"),
        "lefthand" => Some("hand_l"),
        "rightarm" => Some("upper_arm_r"),
        "rightforearm" => Some("forearm_r"),
        "righthand" => Some("hand_r"),
        _ => None,
    }
}

fn map_cmu(lower: &str) -> Option<&'static str> {
    match lower {
        "hips" => Some("pelvis"),
        "lowerback" | "spine" => Some("spine"),
        "spine1" | "thorax" => Some("chest"),
        "neck" | "neck1" => Some("neck"),
        "head" => Some("head"),
        "leftupleg" | "lefthip" => Some("thigh_l"),
        "leftleg" => Some("shin_l"),
        "leftfoot" => Some("foot_l"),
        "rightupleg" | "righthip" => Some("thigh_r"),
        "rightleg" => Some("shin_r"),
        "rightfoot" => Some("foot_r"),
        "leftarm" => Some("upper_arm_l"),
        "leftforearm" => Some("forearm_l"),
        "lefthand" => Some("hand_l"),
        "rightarm" => Some("upper_arm_r"),
        "rightforearm" => Some("forearm_r"),
        "righthand" => Some("hand_r"),
        _ => None,
    }
}

fn map_smpl(lower: &str) -> Option<&'static str> {
    match lower {
        "pelvis" => Some("pelvis"),
        "spine1" => Some("spine"),
        "spine2" | "spine3" => Some("chest"),
        "neck" => Some("neck"),
        "head" => Some("head"),
        "left_hip" => Some("thigh_l"),
        "left_knee" => Some("shin_l"),
        "left_ankle" => Some("foot_l"),
        "right_hip" => Some("thigh_r"),
        "right_knee" => Some("shin_r"),
        "right_ankle" => Some("foot_r"),
        "left_shoulder" => Some("upper_arm_l"),
        "left_elbow" => Some("forearm_l"),
        "left_wrist" => Some("hand_l"),
        "right_shoulder" => Some("upper_arm_r"),
        "right_elbow" => Some("forearm_r"),
        "right_wrist" => Some("hand_r"),
        _ => None,
    }
}

fn map_bone_name(raw_name: &str, map: BvhMap) -> String {
    if map == BvhMap::Raw {
        return raw_name.to_string();
    }
    let stripped = strip_mixamorig_prefix(raw_name);
    let lower = stripped.to_ascii_lowercase();
    let mapped = match map {
        BvhMap::Auto => map_canonical(&lower)
            .or_else(|| map_mixamo(&lower))
            .or_else(|| map_cmu(&lower))
            .or_else(|| map_smpl(&lower)),
        BvhMap::Cmu => map_cmu(&lower),
        BvhMap::Mixamo => map_mixamo(&lower),
        BvhMap::Smpl => map_smpl(&lower),
        BvhMap::Raw => unreachable!(),
    };
    mapped.map(str::to_string).unwrap_or_else(|| raw_name.to_string())
}

#[cfg(test)]
mod tests {
    use super::{parse_bvh, BvhMap};

    fn assert_unit_quat(q: [f64; 4]) {
        let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
        assert!((len_sq - 1.0).abs() < 1e-9, "non-unit quat: {q:?}");
    }

    #[test]
    fn parse_bvh_mixamo_hierarchy_and_motion() {
        let bvh = "\
HIERARCHY
ROOT mixamorig:Hips
{
  OFFSET 0.0 0.0 0.0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT mixamorig:LeftUpLeg
  {
    OFFSET 0.1 -0.05 0.0
    CHANNELS 3 Zrotation Xrotation Yrotation
    JOINT mixamorig:LeftLeg
    {
      OFFSET 0.0 -0.42 0.0
      CHANNELS 3 Zrotation Xrotation Yrotation
      End Site
      {
        OFFSET 0.0 -0.40 0.0
      }
    }
  }
}
MOTION
Frames: 3
Frame Time: 0.033333
1.0 2.0 3.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0
2.0 2.5 1.0 0.0 90.0 0.0 0.0 0.0 90.0 0.0 0.0 0.0
3.0 2.0 3.0 90.0 0.0 0.0 0.0 0.0 0.0 45.0 0.0 0.0
";
        let clip = parse_bvh(bvh, BvhMap::Mixamo, true, 0.5).expect("valid mixamo BVH");
        assert_eq!(clip.frames, 3);
        assert!((clip.frame_time - 0.033333).abs() < 1e-9);
        assert!((clip.src_hip_height - 0.87).abs() < 1e-6);
        assert_eq!(clip.tracks.len(), 3);

        let pelvis = &clip.tracks[0];
        let thigh = &clip.tracks[1];
        let shin = &clip.tracks[2];
        assert_eq!(pelvis.bone, "pelvis");
        assert_eq!(thigh.bone, "thigh_l");
        assert_eq!(shin.bone, "shin_l");

        // Relative root positions with Y-up -> Z-up ([x, -z, y]) and pos_scale = 0.5
        assert_eq!(pelvis.positions.len(), 3);
        assert_eq!(pelvis.positions[0], [0.0, 0.0, 0.0]);
        // Frame 1 delta: [1.0, 0.5, -2.0] -> Y-up->Z-up: [1.0, 2.0, 0.5] * 0.5 = [0.5, 1.0, 0.25]
        assert!((pelvis.positions[1][0] - 0.5).abs() < 1e-9);
        assert!((pelvis.positions[1][1] - 1.0).abs() < 1e-9);
        assert!((pelvis.positions[1][2] - 0.25).abs() < 1e-9);
        // Frame 2 delta: [2.0, 0.0, 0.0] -> [1.0, 0.0, 0.0]
        assert!((pelvis.positions[2][0] - 1.0).abs() < 1e-9);
        assert!(pelvis.positions[2][1].abs() < 1e-9);
        assert!(pelvis.positions[2][2].abs() < 1e-9);

        assert!(thigh.positions.is_empty());
        assert!(shin.positions.is_empty());

        for track in &clip.tracks {
            assert_eq!(track.times.len(), 3);
            assert_eq!(track.rotations.len(), 3);
            for &q in &track.rotations {
                assert_unit_quat(q);
            }
        }

        // Frame 1: pelvis has Xrotation=90 -> qx(90) -> Y-up->Z-up keeps X axis: [sin45, 0, 0, cos45]
        let s45 = std::f64::consts::FRAC_1_SQRT_2;
        assert!((pelvis.rotations[1][0] - s45).abs() < 1e-9);
        assert!(pelvis.rotations[1][1].abs() < 1e-9);
        assert!(pelvis.rotations[1][2].abs() < 1e-9);
        assert!((pelvis.rotations[1][3] - s45).abs() < 1e-9);

        // Frame 1: thigh has Yrotation=90 -> qy(90)=[0, s45, 0, s45] -> Y-up->Z-up: [0, 0, s45, s45]
        assert!(thigh.rotations[1][0].abs() < 1e-9);
        assert!(thigh.rotations[1][1].abs() < 1e-9);
        assert!((thigh.rotations[1][2] - s45).abs() < 1e-9);
        assert!((thigh.rotations[1][3] - s45).abs() < 1e-9);

        // Frame 2: pelvis has Zrotation=90 -> qz(90)=[0, 0, s45, s45] -> Y-up->Z-up: [0, -s45, 0, s45]
        assert!(pelvis.rotations[2][0].abs() < 1e-9);
        assert!((pelvis.rotations[2][1] + s45).abs() < 1e-9);
        assert!(pelvis.rotations[2][2].abs() < 1e-9);
        assert!((pelvis.rotations[2][3] - s45).abs() < 1e-9);
    }

    #[test]
    fn parse_bvh_handles_end_sites_and_channel_orders() {
        let make_bvh = |order: &str| {
            format!(
                "\
HIERARCHY
ROOT Hips
{{
  OFFSET 0.0 0.0 0.0
  CHANNELS 3 {order}
  End Site
  {{
    OFFSET 0.0 -1.0 0.0
  }}
}}
MOTION
Frames: 1
Frame Time: 0.016667
30.0 45.0 60.0
"
            )
        };

        let clip_xyz = parse_bvh(&make_bvh("Xrotation Yrotation Zrotation"), BvhMap::Raw, false, 1.0)
            .expect("XYZ BVH");
        let clip_zxy = parse_bvh(&make_bvh("Zrotation Xrotation Yrotation"), BvhMap::Raw, false, 1.0)
            .expect("ZXY BVH");

        assert_eq!(clip_xyz.tracks.len(), 1);
        assert!(clip_xyz.tracks[0].positions.is_empty());
        let q_xyz = clip_xyz.tracks[0].rotations[0];
        let q_zxy = clip_zxy.tracks[0].rotations[0];
        assert_unit_quat(q_xyz);
        assert_unit_quat(q_zxy);

        let diff = (q_xyz[0] - q_zxy[0]).abs()
            + (q_xyz[1] - q_zxy[1]).abs()
            + (q_xyz[2] - q_zxy[2]).abs()
            + (q_xyz[3] - q_zxy[3]).abs();
        assert!(diff > 1e-3, "expected distinct rotations for XYZ vs ZXY: {q_xyz:?} vs {q_zxy:?}");
    }

    #[test]
    fn parse_bvh_rejects_malformed_input() {
        assert!(parse_bvh("", BvhMap::Auto, true, 1.0).is_err());

        let missing_motion = "\
HIERARCHY
ROOT Hips
{
  OFFSET 0.0 0.0 0.0
  CHANNELS 3 Xrotation Yrotation Zrotation
}
";
        assert!(parse_bvh(missing_motion, BvhMap::Auto, true, 1.0).is_err());

        let truncated_row = "\
HIERARCHY
ROOT Hips
{
  OFFSET 0.0 0.0 0.0
  CHANNELS 3 Xrotation Yrotation Zrotation
}
MOTION
Frames: 1
Frame Time: 0.033333
10.0 20.0
";
        assert!(parse_bvh(truncated_row, BvhMap::Auto, true, 1.0).is_err());

        assert!(parse_bvh(truncated_row, BvhMap::Auto, true, f64::NAN).is_err());
        assert!(parse_bvh(truncated_row, BvhMap::Auto, true, f64::INFINITY).is_err());
        assert!(parse_bvh(truncated_row, BvhMap::Auto, true, 0.0).is_err());
    }
}
