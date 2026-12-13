use crate::utils::{parse_bool, parse_string};
use crate::{Error, Result, sys};
use std::ffi::CString;
use std::num::NonZeroI32;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelCounts {
    pub in_: i32,
    pub out: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Latencies {
    pub in_: i32,
    pub out: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelInfoResponse {
    pub is_active: bool,
    pub group: sys::ChannelGroupIndex,
    /// Raw sample type; an unknown value does not authorize buffer access.
    pub sample_type: sys::SampleType,
    pub name: CString,
}

impl TryFrom<sys::ChannelInfo> for ChannelInfoResponse {
    type Error = Error;

    fn try_from(value: sys::ChannelInfo) -> Result<Self> {
        if value.channel < 0 || value.channel_group < 0 {
            return Err(Error::InvalidResponse {
                operation: "get_channel_info",
                detail: "negative channel or channel group",
            });
        }
        parse_bool("channel.is_input", value.is_input)?;
        Ok(Self {
            is_active: parse_bool("channel.is_active", value.is_active)?,
            group: value.channel_group,
            sample_type: value.sample_type,
            name: parse_string("channel.name", &value.name)?,
        })
    }
}

/// Raw buffer-size facts. `granularity == None` with `min != max` does not
/// establish a continuous set of supported sizes; the host must not infer one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BufferSize {
    pub min: i32,
    pub max: i32,
    pub preferred: i32,
    pub granularity: Option<Granularity>,
}

impl BufferSize {
    /// Classifies a size in ASIO samples from the driver's declaration.
    /// `Some(true)` indicates a candidate, `Some(false)` excludes the size and
    /// `None` means the declaration is inconclusive. Creation can still fail.
    /// A contradictory declaration assembled by the caller returns `None`.
    /// [`Owner::buffer_size`](crate::driver::Owner::buffer_size) rejects it.
    #[must_use]
    pub fn supports(&self, samples: i32) -> Option<bool> {
        // 字段可独立修改。首选值与声明冲突时，不能据此确认任何候选。
        if self.grid_membership(self.preferred) == Some(false) {
            return None;
        }
        if samples == self.preferred {
            return Some(true);
        }
        self.grid_membership(samples)
    }

    fn grid_membership(&self, samples: i32) -> Option<bool> {
        if self.min <= 0 || !(self.min..=self.max).contains(&samples) {
            return Some(false);
        }
        match self.granularity {
            None => None,
            Some(Granularity::Linear { step }) => {
                Some(step.get() > 0 && (samples - self.min) % step.get() == 0)
            }
            Some(Granularity::Exponential) => {
                // 非二次幂下界时，从 min 倍增和区间内绝对二次幂会分歧。
                // 这时只确认驱动明确给出的首选值，不推断其他有争议的尺寸。
                let from_min = samples % self.min == 0
                    && (samples / self.min).cast_unsigned().is_power_of_two();
                let absolute = samples.cast_unsigned().is_power_of_two();
                (from_min == absolute).then_some(from_min)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Granularity {
    /// Supported buffer sizes increase in linear steps (`range.start` + n * `step`)
    Linear { step: NonZeroI32 },
    /// Exponential spacing. See [`BufferSize::supports`] for ambiguous minima.
    Exponential,
}

impl TryFrom<NonZeroI32> for Granularity {
    type Error = Error;

    fn try_from(step: NonZeroI32) -> Result<Self> {
        match step.get() {
            -1 => Ok(Self::Exponential),
            1.. => Ok(Self::Linear { step }),
            _ => Err(Error::InvalidResponse {
                operation: "get_buffer_size",
                detail: "granularity must be -1, zero, or a positive step",
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelId {
    pub input: bool,
    pub index: sys::ChannelIndex,
}
