//! Vorbis setup-header bitstream parser (ported from the validated Step 1 prototype).

use super::super::AudioError;

/// Integer base-2 logarithm as defined by the Vorbis bitstream specification.
fn ilog(value: u64) -> u32 {
    if value == 0 {
        0
    } else {
        64 - value.leading_zeros()
    }
}

/// LSB-first bounded bit reader for Vorbis header parsing.
struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, AudioError> {
        if count > 32 {
            return Err(AudioError::InvalidStream);
        }
        let total_bits = self
            .data
            .len()
            .checked_mul(8)
            .ok_or(AudioError::InvalidStream)?;
        let end = self
            .bit_pos
            .checked_add(count as usize)
            .ok_or(AudioError::InvalidStream)?;
        if end > total_bits {
            return Err(AudioError::InvalidStream);
        }
        let mut value = 0u32;
        for bit in 0..count {
            let byte = self.data[self.bit_pos >> 3];
            let bit_value = u32::from((byte >> (self.bit_pos & 7)) & 1);
            value |= bit_value << bit;
            self.bit_pos += 1;
        }
        Ok(value)
    }
}

fn pow_leq(base: u64, exponent: u32, limit: u64) -> bool {
    let mut value = 1u128;
    let limit = u128::from(limit);
    for _ in 0..exponent {
        value = value.saturating_mul(u128::from(base));
        if value > limit {
            return false;
        }
    }
    true
}

fn parse_codebooks(reader: &mut BitReader<'_>) -> Result<(), AudioError> {
    let codebook_count = reader.read_bits(8)? + 1;
    for _ in 0..codebook_count {
        if reader.read_bits(24)? != 0x56_43_42 {
            return Err(AudioError::InvalidStream);
        }
        let dimensions = reader.read_bits(16)?;
        let entries = reader.read_bits(24)?;
        if dimensions == 0 || entries == 0 {
            return Err(AudioError::InvalidStream);
        }
        let ordered = reader.read_bits(1)? != 0;
        if ordered {
            let _initial_length = reader.read_bits(5)? + 1;
            let mut current = 0u32;
            while current < entries {
                let remaining = entries - current;
                let count = reader.read_bits(ilog(u64::from(remaining)))?;
                if count == 0 || count > remaining {
                    return Err(AudioError::InvalidStream);
                }
                current += count;
            }
        } else {
            let sparse = reader.read_bits(1)? != 0;
            for _ in 0..entries {
                if sparse {
                    if reader.read_bits(1)? != 0 {
                        reader.read_bits(5)?;
                    }
                } else {
                    reader.read_bits(5)?;
                }
            }
        }
        parse_codebook_lookup(reader, dimensions, entries)?;
    }
    Ok(())
}

fn parse_codebook_lookup(
    reader: &mut BitReader<'_>,
    dimensions: u32,
    entries: u32,
) -> Result<(), AudioError> {
    let lookup_type = reader.read_bits(4)?;
    match lookup_type {
        0 => Ok(()),
        1 | 2 => {
            reader.read_bits(32)?;
            reader.read_bits(32)?;
            let value_bits = reader.read_bits(4)? + 1;
            reader.read_bits(1)?;
            let value_count: u64 = if lookup_type == 1 {
                let mut count = 1u64;
                while pow_leq(count + 1, dimensions, u64::from(entries)) {
                    count += 1;
                }
                count
            } else {
                u64::from(entries) * u64::from(dimensions)
            };
            for _ in 0..value_count {
                reader.read_bits(value_bits)?;
            }
            Ok(())
        }
        _ => Err(AudioError::InvalidStream),
    }
}

fn parse_floors(reader: &mut BitReader<'_>) -> Result<(), AudioError> {
    let floor_count = reader.read_bits(6)? + 1;
    for _ in 0..floor_count {
        match reader.read_bits(16)? {
            0 => {
                reader.read_bits(8)?;
                reader.read_bits(16)?;
                reader.read_bits(16)?;
                reader.read_bits(6)?;
                reader.read_bits(8)?;
                let book_count = reader.read_bits(4)? + 1;
                for _ in 0..book_count {
                    reader.read_bits(8)?;
                }
            }
            1 => parse_floor1(reader)?,
            _ => return Err(AudioError::InvalidStream),
        }
    }
    Ok(())
}

fn parse_floor1(reader: &mut BitReader<'_>) -> Result<(), AudioError> {
    let partitions = reader.read_bits(5)?;
    if partitions == 0 {
        return Err(AudioError::InvalidStream);
    }
    let mut partition_classes = Vec::with_capacity(partitions as usize);
    for _ in 0..partitions {
        partition_classes.push(reader.read_bits(4)?);
    }
    let max_class = partition_classes
        .iter()
        .copied()
        .max()
        .ok_or(AudioError::InvalidStream)?;
    let mut class_dimensions = Vec::with_capacity(max_class as usize + 1);
    for _ in 0..=max_class {
        let dimensions = reader.read_bits(3)? + 1;
        let subclasses = reader.read_bits(2)?;
        if subclasses > 0 {
            reader.read_bits(8)?;
        }
        for _ in 0..(1u32 << subclasses) {
            reader.read_bits(8)?;
        }
        class_dimensions.push(dimensions);
    }
    reader.read_bits(2)?;
    let range_bits = reader.read_bits(4)?;
    for class in partition_classes {
        let dimensions = class_dimensions[class as usize];
        for _ in 0..dimensions {
            reader.read_bits(range_bits)?;
        }
    }
    Ok(())
}

fn parse_residues(reader: &mut BitReader<'_>) -> Result<(), AudioError> {
    let residue_count = reader.read_bits(6)? + 1;
    for _ in 0..residue_count {
        if reader.read_bits(16)? > 2 {
            return Err(AudioError::InvalidStream);
        }
        reader.read_bits(24)?;
        reader.read_bits(24)?;
        reader.read_bits(24)?;
        let classifications = reader.read_bits(6)? + 1;
        reader.read_bits(8)?;
        let mut cascades = Vec::with_capacity(classifications as usize);
        for _ in 0..classifications {
            let low = reader.read_bits(3)?;
            let high = reader.read_bits(1)?;
            let cascade = if high != 0 {
                (reader.read_bits(5)? << 3) | low
            } else {
                low
            };
            cascades.push(cascade);
        }
        for cascade in cascades {
            for bit in 0..8 {
                if cascade & (1 << bit) != 0 {
                    reader.read_bits(8)?;
                }
            }
        }
    }
    Ok(())
}

fn parse_mappings(reader: &mut BitReader<'_>, channels: u8) -> Result<u32, AudioError> {
    let mapping_count = reader.read_bits(6)? + 1;
    for _ in 0..mapping_count {
        if reader.read_bits(16)? != 0 {
            return Err(AudioError::InvalidStream);
        }
        let mut submap_count = 1u32;
        if reader.read_bits(1)? != 0 {
            submap_count = reader.read_bits(4)? + 1;
        }
        if reader.read_bits(1)? != 0 {
            let coupling_count = reader.read_bits(8)? + 1;
            let bits = ilog(u64::from(channels.saturating_sub(1)));
            for _ in 0..coupling_count {
                reader.read_bits(bits)?;
                reader.read_bits(bits)?;
            }
        }
        if reader.read_bits(2)? != 0 {
            return Err(AudioError::InvalidStream);
        }
        if submap_count > 1 {
            for _ in 0..channels {
                reader.read_bits(4)?;
            }
        }
        for _ in 0..submap_count {
            reader.read_bits(8)?;
            reader.read_bits(8)?;
            reader.read_bits(8)?;
        }
    }
    Ok(mapping_count)
}

/// Parses the Vorbis setup payload after the 7-byte `\x05vorbis` prefix.
pub(super) fn parse_setup(data: &[u8], channels: u8) -> Result<(Vec<bool>, u8), AudioError> {
    let mut reader = BitReader::new(data);
    parse_codebooks(&mut reader)?;
    let time_count = reader.read_bits(6)? + 1;
    for _ in 0..time_count {
        reader.read_bits(16)?;
    }
    parse_floors(&mut reader)?;
    parse_residues(&mut reader)?;
    let mapping_count = parse_mappings(&mut reader, channels)?;
    let mode_count = reader.read_bits(6)? + 1;
    let mut modes = Vec::with_capacity(mode_count as usize);
    for _ in 0..mode_count {
        let block_flag = reader.read_bits(1)? != 0;
        if reader.read_bits(16)? != 0 || reader.read_bits(16)? != 0 {
            return Err(AudioError::InvalidStream);
        }
        let mapping = reader.read_bits(8)?;
        if mapping >= mapping_count {
            return Err(AudioError::InvalidStream);
        }
        modes.push(block_flag);
    }
    if reader.read_bits(1)? != 1 {
        return Err(AudioError::InvalidStream);
    }
    let mode_bits = ilog(u64::from(mode_count - 1)) as u8;
    Ok((modes, mode_bits))
}

/// Reads the Vorbis mode bits from one audio packet and returns its blocksize.
pub(super) fn packet_blocksize(
    packet: &[u8],
    modes: &[bool],
    mode_bits: u8,
    block_size_0: u32,
    block_size_1: u32,
) -> Result<u32, AudioError> {
    let mut reader = BitReader::new(packet);
    if reader.read_bits(1)? != 0 {
        return Err(AudioError::InvalidStream);
    }
    let mode = reader.read_bits(u32::from(mode_bits))? as usize;
    let block_flag = *modes.get(mode).ok_or(AudioError::InvalidStream)?;
    Ok(if block_flag {
        block_size_1
    } else {
        block_size_0
    })
}
