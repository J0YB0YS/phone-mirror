// Draws the decoded iPhone picture into the window (Direct3D 11, the picture never leaves the graphics card)
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const SHADER: &str = r#"
cbuffer C : register(b0) { float4 rect; float2 src; float2 dst; float p3; float3 pad; };
Texture2D t : register(t0);
SamplerState s : register(s0);
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
V vs(uint i : SV_VertexID) {
    float2 c = float2(i & 1, i >> 1);
    V o;
    o.pos = float4(lerp(rect.x, rect.z, c.x), lerp(rect.y, rect.w, c.y), 0, 1);
    o.uv = c;
    return o;
}
float3 lin(float3 c) { return c <= 0.04045 ? c / 12.92 : pow(abs((c + 0.055) / 1.055), 2.4); }
float3 enc(float3 c) { return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(abs(c), 1 / 2.4) - 0.055; }
float4 ps(V i) : SV_Target {
    // smaller than the original: average the pixels that fall together, so small text stays clean
    float2 r = max(src / dst - 1, 0) / src;
    float3 c = 0;
    if (r.x + r.y > 0) {
        [unroll] for (int y = 0; y < 4; y++)
            [unroll] for (int x = 0; x < 4; x++)
                c += t.SampleLevel(s, i.uv + (float2(x, y) / 4 - 0.375) * r, 0).rgb;
        c /= 16;
    } else c = t.SampleLevel(s, i.uv, 0).rgb;
    if (p3 > 0.5) {
        // iPhone colours are Display P3, the monitor expects sRGB
        float3 l = lin(c);
        l = float3(dot(l, float3(1.2249402, -0.2249404, 0)), dot(l, float3(-0.0420569, 1.0420571, 0)), dot(l, float3(-0.0196376, -0.0786361, 1.0982735)));
        c = enc(saturate(l));
    }
    return float4(c, 1);
}
"#;

#[repr(C)]
struct Consts { rect: [f32; 4], src: [f32; 2], dst: [f32; 2], p3: f32, pad: [f32; 3] }

pub struct Gfx {
    pub d3d: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    samp: ID3D11SamplerState,
    cbuf: ID3D11Buffer,
    size: (u32, u32),
    src: Option<(ID3D11Texture2D, ID3D11ShaderResourceView, u32, u32, bool)>,
}

unsafe fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let (mut blob, mut err) = (None, None);
    D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), None, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut blob, Some(&mut err))?;
    blob.ok_or_else(|| Error::from(E_FAIL))
}
unsafe fn bytes(b: &ID3DBlob) -> &[u8] { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }

impl Drop for Gfx {
    fn drop(&mut self) {
        // let go of the window completely, so the next picture can use it again
        self.src = None;
        unsafe { self.ctx.ClearState(); self.ctx.Flush(); }
    }
}

impl Gfx {
    pub unsafe fn new(hwnd: HWND) -> Result<Self> {
        let mut dev = None;
        let mut ctx = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))
            .or_else(|_| D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)))?;
        let (d3d, ctx) = (dev.unwrap(), ctx.unwrap());
        let dxgi: IDXGIDevice1 = d3d.cast()?;
        let _ = dxgi.SetMaximumFrameLatency(1);
        // stay smooth while a game or an AI program keeps the graphics card busy
        let _ = dxgi.SetGPUThreadPriority(7);
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 8, Height: 8, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default()
        };
        let swap = factory.CreateSwapChainForHwnd(&d3d, hwnd, &desc, None, None)?;
        let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
        let (vb, pb) = (compile(s!("vs"), s!("vs_5_0"))?, compile(s!("ps"), s!("ps_5_0"))?);
        let (mut vs, mut ps, mut samp, mut cbuf) = (None, None, None, None);
        d3d.CreateVertexShader(bytes(&vb), None, Some(&mut vs))?;
        d3d.CreatePixelShader(bytes(&pb), None, Some(&mut ps))?;
        let sd = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default()
        };
        d3d.CreateSamplerState(&sd, Some(&mut samp))?;
        let bd = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Consts>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
        d3d.CreateBuffer(&bd, None, Some(&mut cbuf))?;
        Ok(Self { d3d, ctx, swap, vs: vs.unwrap(), ps: ps.unwrap(), samp: samp.unwrap(), cbuf: cbuf.unwrap(), size: (0, 0), src: None })
    }

    pub fn set_frame(&mut self, f: &decoder::Frame) -> Result<()> {
        // the decoder keeps writing into the same picture: the view on it can be reused
        if let Some(s) = &mut self.src {
            if s.0 == f.texture { s.2 = f.width; s.3 = f.height; s.4 = f.p3; return Ok(()); }
        }
        let mut v = None;
        unsafe { self.d3d.CreateShaderResourceView(&f.texture, None, Some(&mut v))?; }
        self.src = Some((f.texture.clone(), v.unwrap(), f.width, f.height, f.p3));
        Ok(())
    }
    pub fn clear_frame(&mut self) { self.src = None; }
    pub fn lost(&self) -> bool { unsafe { self.d3d.GetDeviceRemovedReason().is_err() } }

    pub fn draw(&mut self, w: u32, h: u32) -> Result<()> {
        if w == 0 || h == 0 { return Ok(()); }
        unsafe {
            if self.size != (w, h) {
                self.ctx.OMSetRenderTargets(None, None);
                self.swap.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.size = (w, h);
            }
            let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            let mut rtv = None;
            self.d3d.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
            let rtv = rtv.unwrap();
            self.ctx.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
            if let Some((_, view, sw, sh, p3)) = &self.src {
                let (sw, sh) = (*sw as f32, *sh as f32);
                let k = (w as f32 / sw).min(h as f32 / sh);
                let (mut dw, mut dh) = ((sw * k).round(), (sh * k).round());
                // a pixel of rounding is not worth a black line
                if (dw - w as f32).abs() <= 2.0 { dw = w as f32; }
                if (dh - h as f32).abs() <= 2.0 { dh = h as f32; }
                let (x, y) = (((w as f32 - dw) / 2.0).floor(), ((h as f32 - dh) / 2.0).floor());
                let c = Consts {
                    rect: [x / w as f32 * 2.0 - 1.0, 1.0 - y / h as f32 * 2.0, (x + dw) / w as f32 * 2.0 - 1.0, 1.0 - (y + dh) / h as f32 * 2.0],
                    src: [sw, sh], dst: [dw, dh], p3: if *p3 { 1.0 } else { 0.0 }, pad: [0.0; 3],
                };
                self.ctx.UpdateSubresource(&self.cbuf, 0, None, &c as *const _ as *const _, 0, 0);
                self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
                self.ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                self.ctx.VSSetShader(&self.vs, None);
                self.ctx.PSSetShader(&self.ps, None);
                self.ctx.VSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
                self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
                self.ctx.PSSetSamplers(0, Some(&[Some(self.samp.clone())]));
                self.ctx.PSSetShaderResources(0, Some(&[Some(view.clone())]));
                self.ctx.Draw(4, 0);
                self.ctx.PSSetShaderResources(0, Some(&[None]));
            }
            self.swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}
