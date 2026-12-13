use crate::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, ObjectFit,
    Pixels, Style, StyleRefinement, Styled, Window,
};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use crate::{DevicePixels, Size};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use objc2_core_foundation::CFRetained;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth};
use refineable::Refineable;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use std::sync::Arc;

/// A source of a surface's content.
pub enum SurfaceSource {
    /// A CoreVideo image buffer
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    Surface(CFRetained<CVPixelBuffer>),
    /// A GPU texture handle (type-erased to avoid depending on wgpu)
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    Texture {
        /// The GPU texture, type-erased (expected to be `Arc<wgpu::Texture>`)
        texture: Arc<dyn std::any::Any + Send + Sync>,
        /// Dimensions of the texture in device pixels
        size: Size<DevicePixels>,
    },
}

impl Clone for SurfaceSource {
    fn clone(&self) -> Self {
        match *self {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            SurfaceSource::Surface(ref buf) => SurfaceSource::Surface(buf.clone()),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            SurfaceSource::Texture { ref texture, size } => SurfaceSource::Texture {
                texture: Arc::clone(texture),
                size,
            },
        }
    }
}

impl std::fmt::Debug for SurfaceSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            SurfaceSource::Surface(ref buf) => f.debug_tuple("Surface").field(buf).finish(),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            SurfaceSource::Texture { size, .. } => f
                .debug_struct("Texture")
                .field("size", &size)
                .finish_non_exhaustive(),
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
impl From<CFRetained<CVPixelBuffer>> for SurfaceSource {
    fn from(value: CFRetained<CVPixelBuffer>) -> Self {
        SurfaceSource::Surface(value)
    }
}

/// A surface element.
pub struct Surface {
    source: SurfaceSource,
    object_fit: ObjectFit,
    style: StyleRefinement,
}

/// Create a new surface element.
pub fn surface(source: impl Into<SurfaceSource>) -> Surface {
    Surface {
        source: source.into(),
        object_fit: ObjectFit::Contain,
        style: Default::default(),
    }
}

impl Surface {
    /// Set the object fit for the image.
    pub fn object_fit(mut self, object_fit: ObjectFit) -> Self {
        self.object_fit = object_fit;
        self
    }
}

impl Element for Surface {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.refine(&self.style);
        let layout_id = window.request_layout(style, [], cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        #[cfg_attr(
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "linux",
                target_os = "freebsd"
            )),
            allow(unused_variables)
        )]
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        #[cfg_attr(
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "linux",
                target_os = "freebsd"
            )),
            allow(unused_variables)
        )]
        window: &mut Window,
        _: &mut App,
    ) {
        let mut style = Style::default();
        style.refine(&self.style);
        window.with_element_opacity(style.opacity, |window| match &self.source {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            SurfaceSource::Surface(surface) => {
                let size = crate::size(
                    CVPixelBufferGetWidth(surface).into(),
                    CVPixelBufferGetHeight(surface).into(),
                );
                let new_bounds = self.object_fit.get_bounds(bounds, size);
                let corner_radii = style.corner_radii.to_pixels(window.rem_size());
                window.paint_surface_with_radii(new_bounds, corner_radii, surface.clone());
            }
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            SurfaceSource::Texture { texture, size } => {
                let new_bounds = self.object_fit.get_bounds(bounds, *size);
                let corner_radii = style.corner_radii.to_pixels(window.rem_size());
                window.paint_surface(new_bounds, corner_radii, Arc::clone(texture), *size);
            }
            #[allow(unreachable_patterns)]
            _ => {}
        });
    }
}

impl Styled for Surface {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "freebsd")))]
mod tests {
    use super::*;
    use crate::{Corners, IntoElement, TestAppContext, point, px, size};

    fn dummy_source() -> SurfaceSource {
        SurfaceSource::Texture {
            texture: Arc::new(()),
            size: size(DevicePixels(100), DevicePixels(100)),
        }
    }

    #[crate::test]
    fn rounded_surface_carries_scaled_radii_into_scene(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();
        window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
            surface(dummy_source())
                .size_full()
                .rounded(px(12.))
                .into_any_element()
        });

        let (radii, expected) = window.update(|window, _| {
            (
                window
                    .rendered_frame
                    .scene
                    .surfaces
                    .last()
                    .map(|painted| painted.corner_radii.top_left),
                px(12.).scale(window.scale_factor()),
            )
        });
        assert_eq!(radii, Some(expected));
    }

    #[crate::test]
    fn radii_larger_than_surface_are_clamped(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();
        window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
            surface(dummy_source())
                .size_full()
                .rounded(px(400.))
                .into_any_element()
        });

        let (radii, expected) = window.update(|window, _| {
            (
                window
                    .rendered_frame
                    .scene
                    .surfaces
                    .last()
                    .map(|painted| painted.corner_radii.top_left),
                px(50.).scale(window.scale_factor()),
            )
        });
        assert_eq!(radii, Some(expected));
    }

    #[crate::test]
    fn plain_surface_has_square_corners(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();
        window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
            surface(dummy_source()).size_full().into_any_element()
        });

        let radii = window.update(|window, _| {
            window
                .rendered_frame
                .scene
                .surfaces
                .last()
                .map(|painted| painted.corner_radii)
        });
        assert_eq!(radii, Some(Corners::default()));
    }
}
