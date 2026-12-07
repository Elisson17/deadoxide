//! zombie.core.SpriteRenderer, zombie.core.sprite.GenericSpriteRenderState / SpriteRenderState /
//! SpriteRenderStateUI, zombie.core.opengl.GLState and zombie.IndieGL: the queue of TextureDraws the main thread
//! fills each frame (the populating render state). One `SpriteRenderer` value per Lua state instead of the
//! `SpriteRenderer.instance` singleton; the render thread (ring buffer, `postRender`) is not ported.
//!
//! Not ported: the cutaway textures, `wallShaderTexRender` and the vertex-colour arrays of
//! GenericSpriteRenderState (null / -1 until the world renderer sets them), the FBO styles (UIManager.useUiFbo is
//! false here), the player cameras of SpriteRenderState.
use super::color::color_to_abgr;
use super::textures::texture::TextureRef;
use super::textures::texture_draw::TextureDraw;

/// The Style a queued sprite carries (zombie.core.Styles.*; only TransparentStyle so far).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    TransparentStyle,
}

impl Style {
    /// `getClass().getSimpleName()`
    pub fn name(self) -> &'static str {
        match self {
            Style::TransparentStyle => "TransparentStyle",
        }
    }
}

/// zombie.core.sprite.GenericSpriteRenderState: the sprites and their styles, `numSprites` long.
#[derive(Default)]
pub struct GenericSpriteRenderState {
    /// `sprite`: the slots made so far (`liveSprites` of them); the first `num_sprites` are queued.
    pub sprite: Vec<TextureDraw>,
    pub style: Vec<Style>,
    pub num_sprites: usize,
    pub default_style: Style,
}

impl GenericSpriteRenderState {
    /// zombie.core.sprite.GenericSpriteRenderState.CheckSpriteSlots: the next slot exists (a new TextureDraw).
    fn check_sprite_slots(&mut self) {
        if self.sprite.len() == self.num_sprites {
            self.sprite.push(TextureDraw::default());
            self.style.push(Style::default());
        }
    }

    /// zombie.core.sprite.GenericSpriteRenderState.render(Texture, float x, y, width, height, r, g, b, a, Consumer)
    /// with a null modifier (a texture that is not ready queues nothing), on the branch without cutaways or wall
    /// shader.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        tex: Option<&TextureRef>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
    ) {
        if tex.is_some_and(|t| !t.borrow().ready) {
            return;
        }
        if a != 0.0 {
            self.check_sprite_slots();
            let n = self.num_sprites;
            self.sprite[n].reset();
            let col0 = color_to_abgr(r, g, b, a);
            let x2 = x + width;
            let y2 = y + height;
            self.sprite[n].create(tex, x, y, x2, y, x2, y2, x, y2, col0, col0, col0, col0);
            self.style[n] = self.default_style;
            self.num_sprites += 1;
        }
    }

    /// zombie.core.sprite.GenericSpriteRenderState.render(Texture, float x, y, width, height, r, g, b, a, u1, v1,
    /// u2, v2, u3, v3, u4, v4, Consumer) with a null modifier: unlike the overload above, no readiness check.
    /// `uv`: the four corners' (u, v), top left, top right, bottom right, bottom left.
    #[allow(clippy::too_many_arguments)]
    pub fn render_uv(
        &mut self,
        tex: Option<&TextureRef>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        uv: [f32; 8],
    ) {
        if a != 0.0 {
            self.check_sprite_slots();
            let n = self.num_sprites;
            let d = &mut self.sprite[n];
            d.reset();
            let col = color_to_abgr(r, g, b, a);
            let x2 = x + width;
            let y2 = y + height;
            d.create(tex, x, y, x2, y, x2, y2, x, y2, col, col, col, col);
            [d.u0, d.v0, d.u1, d.v1, d.u2, d.v2, d.u3, d.v3] = uv;
            self.style[n] = self.default_style;
            self.num_sprites += 1;
        }
    }

    /// zombie.core.sprite.GenericSpriteRenderState.glEnable
    pub fn gl_enable(&mut self, a: i32) {
        self.check_sprite_slots();
        self.sprite[self.num_sprites].gl_enable(a);
        self.style[self.num_sprites] = Style::TransparentStyle;
        self.num_sprites += 1;
    }

    /// zombie.core.sprite.GenericSpriteRenderState.glDisable
    pub fn gl_disable(&mut self, a: i32) {
        self.check_sprite_slots();
        self.sprite[self.num_sprites].gl_disable(a);
        self.style[self.num_sprites] = self.default_style;
        self.num_sprites += 1;
    }

    /// zombie.core.sprite.GenericSpriteRenderState.glBlendFuncSeparate
    pub fn gl_blend_func_separate(&mut self, a: i32, b: i32, c: i32, d: i32) {
        self.check_sprite_slots();
        self.sprite[self.num_sprites].gl_blend_func_separate(a, b, c, d);
        self.style[self.num_sprites] = Style::TransparentStyle;
        self.num_sprites += 1;
    }
}

/// zombie.core.sprite.SpriteRenderState: the main sprite list and the UI one (SpriteRenderStateUI, `active` only
/// while it clears).
#[derive(Default)]
pub struct SpriteRenderState {
    pub main: GenericSpriteRenderState,
    pub state_ui: GenericSpriteRenderState,
    pub state_ui_active: bool,
}

impl SpriteRenderState {
    /// zombie.core.sprite.SpriteRenderState.getActiveState
    pub fn get_active_state(&mut self) -> &mut GenericSpriteRenderState {
        if self.state_ui_active {
            &mut self.state_ui
        } else {
            &mut self.main
        }
    }
}

/// zombie.core.opengl.IOpenGLState for one value: `set` queues the change when dirty or different.
#[derive(Clone, Copy)]
struct GlValue<T: Copy + PartialEq> {
    current: T,
    dirty: bool,
}

impl<T: Copy + PartialEq> GlValue<T> {
    fn new(current: T) -> Self {
        GlValue {
            current,
            dirty: true,
        }
    }

    /// zombie.core.opengl.IOpenGLState.set: true when `Set` runs.
    fn set(&mut self, value: T) -> bool {
        if self.dirty || value != self.current {
            self.dirty = false;
            self.current = value;
            true
        } else {
            false
        }
    }
}

/// zombie.core.opengl.GLState: the states the UI frame touches.
#[derive(Clone, Copy)]
struct GlState {
    /// GLState.Blend (CBlend: current value true)
    blend: GlValue<bool>,
    /// GLState.BlendFuncSeparate (Base4Ints: 0, 0, 0, 0)
    blend_func_separate: GlValue<[i32; 4]>,
    /// GLState.DepthTest (CDepthTest: current value false)
    depth_test: GlValue<bool>,
}

impl Default for GlState {
    fn default() -> Self {
        GlState {
            blend: GlValue::new(true),
            blend_func_separate: GlValue::new([0; 4]),
            depth_test: GlValue::new(false),
        }
    }
}

/// zombie.core.SpriteRenderer: the populating state and the GL state cache in front of it.
pub struct SpriteRenderer {
    /// `states.getPopulating()` (the render thread's two other states are not ported).
    pub populating: SpriteRenderState,
    /// SpriteRenderer.glBlendfuncEnabled
    pub gl_blendfunc_enabled: bool,
    gl_state: GlState,
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        SpriteRenderer {
            populating: SpriteRenderState::default(),
            gl_blendfunc_enabled: true,
            gl_state: GlState::default(),
        }
    }
}

impl SpriteRenderer {
    /// zombie.core.sprite.SpriteRenderState.prePopulating (the part the UI frame needs): both sprite lists cleared
    /// (GenericSpriteRenderState.clear: `numSprites = 0`, the slots kept), TransparentStyle as the default style,
    /// GLState.startFrame (every state dirty).
    pub fn pre_populating(&mut self) {
        let p = &mut self.populating;
        p.state_ui.num_sprites = 0;
        p.main.num_sprites = 0;
        p.main.default_style = Style::TransparentStyle;
        self.gl_state.blend.dirty = true;
        self.gl_state.blend_func_separate.dirty = true;
        self.gl_state.depth_test.dirty = true;
    }

    /// zombie.core.SpriteRenderer.renderi(Texture, int x, y, width, height, float r, g, b, a, Consumer) with a null
    /// modifier.
    #[allow(clippy::too_many_arguments)]
    pub fn renderi(
        &mut self,
        tex: Option<&TextureRef>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
    ) {
        self.populating.get_active_state().render(
            tex,
            x as f32,
            y as f32,
            width as f32,
            height as f32,
            r,
            g,
            b,
            a,
        );
    }

    /// zombie.IndieGL.enableBlend: GLState.Blend.set(TRUE) (CBlend.Set: SpriteRenderer.glEnable(GL_BLEND)).
    pub fn indie_enable_blend(&mut self) {
        if self.gl_state.blend.set(true) {
            self.populating.get_active_state().gl_enable(3042);
        }
    }

    /// zombie.IndieGL.disableDepthTest: GLState.DepthTest.set(FALSE) (CDepthTest.Set: glDisable(GL_DEPTH_TEST)).
    pub fn indie_disable_depth_test(&mut self) {
        if self.gl_state.depth_test.set(false) {
            self.populating.get_active_state().gl_disable(2929);
        }
    }

    /// zombie.IndieGL.glBlendFunc: GLState.BlendFuncSeparate.set(a, b, a, b) when glBlendfuncEnabled.
    pub fn indie_gl_blend_func(&mut self, a: i32, b: i32) {
        self.indie_gl_blend_func_separate(a, b, a, b);
    }

    /// zombie.IndieGL.glBlendFuncSeparate (CBlendFuncSeparate.Set: SpriteRenderer.glBlendFuncSeparate).
    pub fn indie_gl_blend_func_separate(&mut self, a: i32, b: i32, c: i32, d: i32) {
        if self.gl_blendfunc_enabled && self.gl_state.blend_func_separate.set([a, b, c, d]) {
            self.populating
                .get_active_state()
                .gl_blend_func_separate(a, b, c, d);
        }
    }
}
