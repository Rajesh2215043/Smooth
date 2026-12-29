//! Minimal effect graph nodes for `CompositionEffectFactory`: the compositor only needs to be
//! told which Direct2D effect it is and what its properties are.
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;

pub enum Value {
    F32(f32),
    U32(u32),
    Bool(bool),
    Mat3x2([f32; 6]),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    id: GUID,
    values: Vec<Value>,
    sources: Vec<IGraphicsEffectSource>,
}

impl Effect {
    pub fn saturation(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Effect { id: CLSID_D2D1Saturation, values: vec![Value::F32(amount)], sources: vec![source] }.into()
    }
    pub fn blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        // Deviation, optimisation (balanced), border (hard: no transparent edge creeping in).
        Effect { id: CLSID_D2D1GaussianBlur, values: vec![Value::F32(sigma), Value::U32(1), Value::U32(1)], sources: vec![source] }.into()
    }
    pub fn affine_transform(source: IGraphicsEffectSource, sx: f32, sy: f32, tx: f32, ty: f32) -> IGraphicsEffect {
        Effect {
            id: CLSID_D2D12DAffineTransform,
            values: vec![Value::U32(1), Value::U32(0), Value::Mat3x2([sx, 0.0, 0.0, sy, tx, ty]), Value::F32(0.0)],
            sources: vec![source],
        }
        .into()
    }
    pub fn linear_transfer(source: IGraphicsEffectSource, offset: f32, slope: f32) -> IGraphicsEffect {
        Effect {
            id: CLSID_D2D1LinearTransfer,
            values: vec![
                Value::F32(offset), Value::F32(slope), Value::Bool(false),
                Value::F32(offset), Value::F32(slope), Value::Bool(false),
                Value::F32(offset), Value::F32(slope), Value::Bool(false),
                Value::F32(0.0), Value::F32(1.0), Value::Bool(true),
                Value::Bool(true),
            ],
            sources: vec![source],
        }
        .into()
    }
    /// Liquid Glass center graph matching `rust-glass` `Material::CLEAR` / `REGULAR`:
    /// crystal-clear center (`<= 0.6 px` blur, never frosted when intensity decreases) + Apple tone mapping.
    pub fn liquid_tone_blur(source: IGraphicsEffectSource, intensity: f32, dark: bool) -> IGraphicsEffect {
        let sat_amount = if dark { 1.16 + 0.16 * intensity } else { 1.12 + 0.14 * intensity };
        let sat = Self::saturation(source, sat_amount.clamp(1.0, 1.65));
        let blur_sigma = (0.55 * intensity).clamp(0.0, 1.1);
        let base: IGraphicsEffect = if blur_sigma > 0.08 {
            Self::blur(sat.cast().unwrap(), blur_sigma)
        } else {
            sat
        };
        let (lo, hi) = if dark {
            // `Material::REGULAR` / `CLEAR` dark tone curve: deep smoked glass, bright highlights stay luminous.
            (0.08 * intensity.clamp(0.0, 1.3), (0.86 - 0.18 * intensity.clamp(0.0, 1.2)).max(0.55))
        } else {
            (0.24 * intensity.clamp(0.0, 1.2), 0.992)
        };
        Self::linear_transfer(base.cast().unwrap(), lo, hi - lo)
    }
    /// Curved-bevel optical magnification + inward pixel shift anchored to an element's screen center `(cx, cy)`.
    pub fn liquid_edge_bend(source: IGraphicsEffectSource, sx: f32, sy: f32, cx: f32, cy: f32, dx: f32, dy: f32, intensity: f32, dark: bool) -> IGraphicsEffect {
        let tx = cx * (1.0 - sx) + dx;
        let ty = cy * (1.0 - sy) + dy;
        let warped = Self::affine_transform(source, sx, sy, tx, ty);
        let sat = Self::saturation(warped.cast().unwrap(), (1.28 + 0.22 * intensity).clamp(1.0, 1.8));
        let (lo, hi) = if dark {
            (0.10 * intensity.clamp(0.0, 1.3), (0.94 - 0.12 * intensity.clamp(0.0, 1.2)).max(0.62))
        } else {
            (0.26 * intensity.clamp(0.0, 1.2), 0.995)
        };
        Self::linear_transfer(sat.cast().unwrap(), lo, hi - lo)
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match self.values.get(i as usize) {
            Some(Value::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(Value::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            Some(Value::Bool(v)) => PropertyValue::CreateBoolean(*v)?.cast(),
            Some(Value::Mat3x2(v)) => PropertyValue::CreateSingleArray(v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(i as usize).cloned().ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
