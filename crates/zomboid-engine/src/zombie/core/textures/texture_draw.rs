//! zombie.core.textures.TextureDraw: one queued draw of the sprite renderer (a quad, or a GL state change).
//!
//! Only what UIManager.render reaches without a renderer is ported: the untextured quad (`tex == null`: no texture is
//! ever ready in the port, see GenericSpriteRenderState.render) and the GL state entries GLState emits. The other
//! types, the second and third textures, the z/chunkDepth statics (always 0 here) and `postRender` are not ported.

/// zombie.core.textures.TextureDraw.Type (the constants the port queues; the enum has many more).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Type {
    #[default]
    GlDraw,
    GlEnable,
    GlDisable,
    GlBlendFuncSeparate,
}

impl Type {
    /// The Java constant's name (`Enum.toString`).
    pub fn name(self) -> &'static str {
        match self {
            Type::GlDraw => "glDraw",
            Type::GlEnable => "glEnable",
            Type::GlDisable => "glDisable",
            Type::GlBlendFuncSeparate => "glBlendFuncSeparate",
        }
    }
}

/// zombie.core.textures.TextureDraw, the fields the ported types write. `Default` is `new TextureDraw()`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureDraw {
    pub r#type: Type,
    pub flipped: bool,
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
    pub col0: i32,
    pub col1: i32,
    pub col2: i32,
    pub col3: i32,
    pub x0: f32,
    pub x1: f32,
    pub x2: f32,
    pub x3: f32,
    pub y0: f32,
    pub y1: f32,
    pub y2: f32,
    pub y3: f32,
    pub u0: f32,
    pub u1: f32,
    pub u2: f32,
    pub u3: f32,
    pub v0: f32,
    pub v1: f32,
    pub v2: f32,
    pub v3: f32,
    pub single_col: bool,
}

impl TextureDraw {
    /// zombie.core.textures.TextureDraw.reset (the fields the port has).
    pub fn reset(&mut self) {
        self.r#type = Type::GlDraw;
        self.flipped = false;
        self.col0 = -1;
        self.col1 = -1;
        self.col2 = -1;
        self.col3 = -1;
        self.single_col = true;
        self.x0 = -1.0;
        self.x1 = -1.0;
        self.x2 = -1.0;
        self.x3 = -1.0;
        self.y0 = -1.0;
        self.y1 = -1.0;
        self.y2 = -1.0;
        self.y3 = -1.0;
    }

    /// zombie.core.textures.TextureDraw.Create(TextureDraw, Texture, x1..y4, int c1..c4, Consumer) with a null
    /// texture and no modifier: the default UVs (0,0) (1,0) (1,1) (0,1), then the 22-argument Create.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        c0: i32,
        c1: i32,
        c2: i32,
        c3: i32,
    ) {
        self.single_col = c0 == c1 && c0 == c2 && c0 == c3;
        self.x0 = x0;
        self.y0 = y0;
        self.x1 = x1;
        self.y1 = y1;
        self.x2 = x2;
        self.y2 = y2;
        self.x3 = x3;
        self.y3 = y3;
        self.col0 = c0;
        self.col1 = c1;
        self.col2 = c2;
        self.col3 = c3;
        self.u0 = 0.0;
        self.u1 = 1.0;
        self.u2 = 1.0;
        self.u3 = 0.0;
        self.v0 = 0.0;
        self.v1 = 0.0;
        self.v2 = 1.0;
        self.v3 = 1.0;
    }

    /// zombie.core.textures.TextureDraw.glEnable
    pub fn gl_enable(&mut self, a: i32) {
        self.r#type = Type::GlEnable;
        self.a = a;
    }

    /// zombie.core.textures.TextureDraw.glDisable
    pub fn gl_disable(&mut self, a: i32) {
        self.r#type = Type::GlDisable;
        self.a = a;
    }

    /// zombie.core.textures.TextureDraw.glBlendFuncSeparate
    pub fn gl_blend_func_separate(&mut self, a: i32, b: i32, c: i32, d: i32) {
        self.r#type = Type::GlBlendFuncSeparate;
        self.a = a;
        self.b = b;
        self.c = c;
        self.d = d;
    }
}
