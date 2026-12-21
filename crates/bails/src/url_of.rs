//! The URLs a component's attribute shows (#1125): an image's `src`, a video's `poster`, a frame's `src`.

use std::borrow::Cow;

use crate::asset::Asset;
use crate::components::AttributeValue;
use crate::handle::Handle;
use crate::{DataPage, Error, ErrorKind, RenderContext, Resource, Result};

/// The URL of a page, a resource or an asset, as the value of an attribute (#1125), written when the element renders.
///
/// ```
/// use bails::{ComponentExt, Container, UrlOf};
/// # #[derive(serde::Serialize, serde::Deserialize)]
/// # struct PhotoId { id: u32 }
/// # struct Photo;
/// # impl bails::Resource for Photo {
/// #     type Params = PhotoId;
/// #     async fn respond(_: PhotoId, _: &bails::ResourceContext<'_>) -> bails::Result<bails::Answer> { unimplemented!() }
/// # }
/// struct Customer {
///     photo: u32,
/// }
///
/// // In an `<img bails:id="photo" alt="">`.
/// let photo = Container::empty()
///     .set_attribute("src", |customer: &Customer| UrlOf::resource::<Photo>(PhotoId { id: customer.photo }));
/// ```
///
/// What is not mounted, or whose path its parameters do not fit, fails the render with the component's path.
pub struct UrlOf(Box<Write>);

/// Writes the URL for the component being rendered.
type Write = dyn FnOnce(&RenderContext<'_>) -> Result<String> + Send;

impl UrlOf {
    /// The URL of the mounted resource `R` with `params`, as [`RenderContext::url_of_resource`] gives it.
    pub fn resource<R: Resource>(params: R::Params) -> Self
    where
        R::Params: Send + 'static,
    {
        Self(Box::new(move |cx| cx.url_of_resource::<R>(&params)))
    }

    /// The URL of page `P` with `params`, as [`RenderContext::url_of`] gives it: for an `<iframe>`. A link is a
    /// [`PageLink`](crate::PageLink).
    pub fn page<P: DataPage>(params: P::Params) -> Self
    where
        P::Params: Send + 'static,
    {
        Self(Box::new(move |cx| cx.url_of::<P>(&params)))
    }

    /// The URL of the component's own resource `name` ([`with_resource`](crate::ComponentExt::with_resource)), which
    /// reads the version of the page's state being rendered.
    pub fn own(name: impl Into<Cow<'static, str>>) -> Self {
        let name = name.into();
        Self(Box::new(move |cx| Ok(cx.resource_url(&name))))
    }

    /// The URL of `asset`, in its form for the page's language and style.
    pub fn asset(asset: &'static Asset) -> Self {
        Self(Box::new(move |cx| Ok(cx.url_of_asset(asset))))
    }

    /// The URL of `path` within the application, as [`RenderContext::url_of_path`] gives it.
    pub fn path(path: impl Into<Cow<'static, str>>) -> Self {
        let path = path.into();
        Self(Box::new(move |cx| cx.url_of_path(&path)))
    }

    /// The place of the component that carries `handle` within the page shown (#1385), `#bails-form:name`, as Wicket's
    /// `Link.setAnchor`: of several, the one nearest to the component being rendered. See
    /// [`PageLink::to_component`](crate::PageLink::to_component).
    pub fn component(handle: Handle) -> Self {
        Self(Box::new(move |cx| cx.url_of_component(handle)))
    }

    /// The same URL, to the place within it that `fragment` names (#1385), as the `id` of an element: `payment` for
    /// `/orders/7#payment`. It is percent-encoded here; an empty one is none.
    pub fn with_fragment(self, fragment: impl Into<Cow<'static, str>>) -> Self {
        let fragment = fragment.into();
        Self(Box::new(move |cx| {
            (self.0)(cx).map(|url| crate::app::routes::with_fragment(url, &fragment))
        }))
    }

    fn write(self, cx: &RenderContext<'_>) -> Result<String> {
        (self.0)(cx).map_err(|error| {
            Error::new(
                error.kind(),
                format!("a URL of the component `{}`: {}", cx.path(), error.message()),
            )
        })
    }
}

impl AttributeValue for UrlOf {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        self.write(cx).map(Some)
    }
}

/// The `srcset` of an `<img>` or a `<source>` (#1125): one picture in several sizes, of which the browser takes one.
///
/// ```
/// use bails::{SrcSet, UrlOf};
///
/// let by_width = SrcSet::widths([(UrlOf::path("/cover-480.jpg"), 480), (UrlOf::path("/cover-960.jpg"), 960)]);
/// let by_density = SrcSet::densities([(UrlOf::path("/logo.png"), 1.0), (UrlOf::path("/logo-2x.png"), 2.0)]);
/// ```
///
/// Without pictures, no attribute is written.
pub struct SrcSet(Vec<(UrlOf, Size)>);

#[derive(Clone, Copy)]
enum Size {
    Width(u32),
    Density(f32),
}

impl SrcSet {
    /// The pictures by their width in pixels, `480w`; the element says in `sizes` how wide it shows them.
    pub fn widths(pictures: impl IntoIterator<Item = (UrlOf, u32)>) -> Self {
        Self(
            pictures
                .into_iter()
                .map(|(url, width)| (url, Size::Width(width)))
                .collect(),
        )
    }

    /// The pictures by the density of the screen they are for, `2x`.
    pub fn densities(pictures: impl IntoIterator<Item = (UrlOf, f32)>) -> Self {
        Self(
            pictures
                .into_iter()
                .map(|(url, density)| (url, Size::Density(density)))
                .collect(),
        )
    }
}

impl AttributeValue for SrcSet {
    fn into_attribute(self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        let mut set = String::new();
        for (url, size) in self.0 {
            let size = match size {
                Size::Width(width) if width > 0 => format!("{width}w"),
                Size::Density(density) if density.is_finite() && density > 0.0 => format!("{density}x"),
                Size::Width(_) | Size::Density(_) => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!("a picture of `{}`'s srcset has a size that is not above 0", cx.path()),
                    ));
                }
            };
            if !set.is_empty() {
                set.push_str(", ");
            }
            // A comma at the start or the end of a URL would be read as the set's.
            set.push_str(&url.write(cx)?.replace(',', "%2C"));
            set.push(' ');
            set.push_str(&size);
        }
        Ok((!set.is_empty()).then_some(set))
    }
}
