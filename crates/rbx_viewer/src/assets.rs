//! Turns the asset references a DOM carries into decoded images or parsed
//! meshes.
//!
//! This is where `rbx_assets` (cache, native Studio content, decoding) meets
//! `rbx_cloud` (the network): the orphan rule puts the [`AssetFetcher`] impl
//! bridging the two here rather than in either crate.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) use rbx_assets::wrapped_image;
use rbx_assets::{decode_image, AssetError, AssetRef, AssetResolver, FetchError};
#[cfg(not(target_arch = "wasm32"))]
use rbx_assets::{AssetCache, AssetFetcher, NativeContent};
#[cfg(not(target_arch = "wasm32"))]
use rbx_cloud::{Client, CloudError};

use crate::load::Source;

/// Six in flight keeps a place with a few dozen textures fast.
///
/// The ceiling it has to respect is the Open Cloud one, which the keyed asset
/// route reports as `x-ratelimit-limit: 1000, 1000;w=60`: a thousand requests
/// a minute, shared across every key an owner holds. A private asset costs one
/// of those (the CDN download is another host), and six
/// workers turning them around in a few hundred milliseconds each sit just
/// under that rate, so only a place with more than about a thousand private
/// assets, or a second tool on the same key, crosses it. Roblox publishes no
/// per-endpoint number for this route and warns that undocumented limits apply
/// besides (creator-docs `content/en-us/cloud/reference/rate-limits.md`), so
/// the defence that matters is `rbx_cloud`'s backoff on the 429, not a smaller
/// pool that would slow every load for the sake of the rare one.
pub(crate) const WORKERS: usize = 6;

/// A decoded image, tightly packed RGBA8, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
}

impl Image {
    /// One the size of `self` without its texels: a picture that is on the
    /// GPU already and that [`crate::look::again`] can make once more.
    pub(crate) fn spent(&self) -> Image {
        Image {
            width: self.width,
            height: self.height,
            pixels: Vec::new(),
        }
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.pixels.is_empty() && self.width > 0
    }

    /// Whether any pixel is less than fully opaque, which decides if the quads
    /// using it can be drawn in the opaque pass.
    pub(crate) fn has_alpha(&self) -> bool {
        self.pixels.iter().skip(3).step_by(4).any(|&a| a != u8::MAX)
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct CloudFetcher(Client);

#[cfg(not(target_arch = "wasm32"))]
impl AssetFetcher for CloudFetcher {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError> {
        self.0
            .asset(id)
            .map(|content| content.bytes)
            .map_err(|err| fetch_error(id, err))
    }

    fn fetch_thumb(&self, spec: &str) -> Result<Vec<u8>, FetchError> {
        self.0.rbxthumb(spec).map_err(|err| fetch_error(0, err))
    }
}

/// An asset that is not there to be had is a different answer from a
/// request that did not complete: the first is final (see [`Failure`]), the
/// second is worth asking again.
///
/// The line is where the status came from. A 4xx is the service's verdict on
/// this request, the asset is gone, or the key does not cover it, and the
/// next load asks with the same key and hears the same thing. A 5xx, a rate
/// limit `rbx_cloud` already backed off on four times (see its `retry`
/// module) and a transport error are all about the moment.
#[cfg(not(target_arch = "wasm32"))]
fn fetch_error(id: u64, err: CloudError) -> FetchError {
    match err {
        CloudError::Http {
            status: 404 | 410, ..
        } => FetchError::NotFound(id),
        // 408 is the one 4xx that says "ask again": the request timed out
        // on the way, not on its merits.
        CloudError::Http { status, .. } if (400..500).contains(&status) && status != 408 => {
            FetchError::Refused {
                id,
                message: format!("HTTP {status}"),
            }
        }
        err => FetchError::Other {
            id,
            message: err.to_string(),
        },
    }
}

/// Why a reference could not be answered, and whether asking again on a
/// later load could change that. A transient failure is the machine's, not
/// the asset's, a request that did not complete, a cache that would not
/// write, a key not yet configured, and worth one more try per load. A
/// 404, a file the content package does not hold or bytes that will not
/// decode are not: asking again cannot change the answer, and on a real
/// place the ask is the expensive part (a package scan, a round trip), so
/// `load::Resident` keeps those for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) warning: String,
    pub(crate) transient: bool,
}

impl Failure {
    pub(crate) fn resolving(reference: &AssetRef, err: &AssetError) -> Self {
        Failure {
            warning: format!("{}: {err}", describe(reference)),
            transient: transient(err),
        }
    }
}

/// See [`Failure`]: whether `err` says something about this machine right
/// now rather than about the asset.
fn transient(err: &AssetError) -> bool {
    match err {
        AssetError::Cache(_) | AssetError::Network(_) => true,
        // Everything `rbx_cloud` reports that is not a plain "not there":
        // transport, a rate limit, a key the next load may find configured.
        AssetError::Fetch(FetchError::Other { .. }) => true,
        // As the path's own error was: its stand-in's download is retried
        // only on a later run, like the path's.
        AssetError::StandInFailed(path, ..) => transient(path),
        AssetError::Empty
        | AssetError::Fetch(FetchError::NotFound(_))
        | AssetError::Fetch(FetchError::Refused { .. })
        | AssetError::UnknownNativePackage(..)
        | AssetError::NativeFileNotFound(_)
        | AssetError::Zip(_)
        | AssetError::ImageDecode(_)
        | AssetError::PackageTooLarge { .. } => false,
    }
}

/// What one reference turned into: the decoded value, or why it could not,
/// kept by reference so a caller that remembers results across reloads (see
/// `load::Resident`) can remember the failures too.
pub(crate) type Keyed<T> = HashMap<AssetRef, Result<T, Failure>>;

/// Resolves and decodes every reference into an [`Image`], with every failure
/// still attached to the reference it belongs to.
///
/// Failures are warnings, not errors: a texture that will not download leaves
/// its face bare, which is a far better outcome than refusing to open the file.
/// Kept against the reference so a caller with somewhere to show them (the
/// Output dock) can, without changing what already goes to stderr.
pub(crate) fn load_images(references: &[AssetRef]) -> Keyed<Image> {
    load_with("textures", references, fetch_image)
}

/// Resolves and parses every reference into a [`rbx_mesh::Mesh`]; a failure
/// (an unknown mesh version, a network error, a corrupt download, ...) is a warning
/// against its reference, not an error: `Scene::resolve_file_meshes` leaves
/// the affected `MeshPart`/`SpecialMesh` drawing its fallback box.
pub(crate) fn load_meshes(references: &[AssetRef]) -> Keyed<rbx_mesh::SkinnedMesh> {
    load_with("meshes", references, fetch_mesh)
}

/// Resolves every reference to its raw bytes, for assets whose format the
/// scene decodes itself (legacy union assets are `.rbxm` files).
pub(crate) fn load_bytes(references: &[AssetRef]) -> Keyed<Vec<u8>> {
    load_with("unions", references, fetch_bytes)
}

/// The cache-and-network resolver behind every background fetch, see
/// [`crate::load::Source`], whose three methods are the same three decoders
/// [`load_images`]/[`load_meshes`]/[`load_bytes`] run in their own pool.
struct Resolved(AssetResolver);

impl Source for Resolved {
    fn image(&self, reference: &AssetRef) -> Result<Image, Failure> {
        fetch_image(&self.0, reference)
    }

    fn mesh(&self, reference: &AssetRef) -> Result<rbx_mesh::SkinnedMesh, Failure> {
        fetch_mesh(&self.0, reference)
    }

    fn bytes(&self, reference: &AssetRef) -> Result<Vec<u8>, Failure> {
        fetch_bytes(&self.0, reference)
    }
}

/// Stands in where no resolver could be built at all (no cache directory,
/// say), so every reference is *answered* with that reason rather than left
/// in flight forever, a viewport waiting on a fetch that can never land
/// would keep its placeholders and never say why. Transient, for the same
/// reason [`load_with`]'s is: the next load may find the machine fixed.
struct Unavailable(String);

impl Unavailable {
    fn failure(&self) -> Failure {
        Failure {
            warning: self.0.clone(),
            transient: true,
        }
    }
}

impl Source for Unavailable {
    fn image(&self, _reference: &AssetRef) -> Result<Image, Failure> {
        Err(self.failure())
    }

    fn mesh(&self, _reference: &AssetRef) -> Result<rbx_mesh::SkinnedMesh, Failure> {
        Err(self.failure())
    }

    fn bytes(&self, _reference: &AssetRef) -> Result<Vec<u8>, Failure> {
        Err(self.failure())
    }
}

/// [`source`] through `resolver`, its cache first and then its fetcher.
pub(crate) fn resolved(resolver: AssetResolver) -> Arc<dyn Source> {
    Arc::new(Resolved(resolver))
}

/// What the background workers resolve through. Built once per streaming
/// loader, not once per batch the way [`load_with`] builds one.
pub(crate) fn source() -> Arc<dyn Source> {
    match resolver() {
        Ok(resolver) => resolved(resolver),
        Err(err) => {
            let message = format!("rbxview: no assets ({err})");
            eprintln!("{message}");
            Arc::new(Unavailable(message))
        }
    }
}

/// Shared worker-pool machinery behind [`load_images`], [`load_meshes`] and
/// [`load_bytes`]: same bounded concurrency, same disk cache, same
/// warn-and-skip failure handling, only what a resolved
/// [`Asset`](rbx_assets::Asset) turns into differs.
///
/// Every warning is the same text already `eprintln!`'d, kept against its
/// reference for a caller (`Loaded::from_dom`, ultimately the Output dock)
/// that wants to show it somewhere besides stderr; the CLI's stderr output is
/// unchanged either way. When no resolver could be built at all (no cache
/// directory, say) every reference fails with that one message: it then
/// reaches the caller through the same channel as any other failure, keyed
/// by references the caller actually looks up, and, transient, since it is
/// the machine's fault, is retried by the next load once that is fixed.
fn load_with<T: Send>(
    label: &str,
    references: &[AssetRef],
    decode: impl Fn(&AssetResolver, &AssetRef) -> Result<T, Failure> + Sync,
) -> Keyed<T> {
    if references.is_empty() {
        return HashMap::new();
    }

    let resolver = match resolver() {
        Ok(resolver) => resolver,
        Err(err) => {
            let message = format!("rbxview: no {label} ({err})");
            eprintln!("{message}");
            let failure = Failure {
                warning: message,
                transient: true,
            };
            return references
                .iter()
                .map(|reference| (reference.clone(), Err(failure.clone())))
                .collect();
        }
    };

    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results = Mutex::new(HashMap::new());

    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(references.len()) {
            scope.spawn(|| {
                while let Some(reference) = references.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = decode(&resolver, reference);
                    results
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(reference.clone(), result);
                    progress(
                        label,
                        done.fetch_add(1, Ordering::Relaxed) + 1,
                        references.len(),
                    );
                }
            });
        }
    });
    eprintln!();

    let results: Keyed<T> = results.into_inner().unwrap_or_else(|e| e.into_inner());
    // After the progress line is finished, so a warning never lands in the
    // middle of it.
    for failure in results.values().filter_map(|result| result.as_ref().err()) {
        if failure.warning.is_empty() {
            continue;
        }
        eprintln!("warning: {}", failure.warning);
    }
    results
}

pub(crate) fn resolver() -> Result<AssetResolver, String> {
    #[cfg(test)]
    {
        if let Some(failure) = tests::forced_failure() {
            return Err(failure);
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        // A browser build asks `rbxview --serve` instead, see `web`.
        Err("no disk cache or network in a browser".to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let cache = AssetCache::new(None).map_err(|err| err.to_string())?;
        let native = NativeContent::new(cache.native_packages_dir());
        let client = Client::signed_in();

        Ok(AssetResolver::new(
            cache,
            Box::new(CloudFetcher(client)),
            native,
        ))
    }
}

fn fetch_image(resolver: &AssetResolver, reference: &AssetRef) -> Result<Image, Failure> {
    if let Some(rbx_dom::editable::Editable::Image(pixels)) =
        crate::textures::editable_of(reference)
    {
        let pixels = rbx_dom::editable::lock(&pixels);
        return Ok(Image {
            width: pixels.width,
            height: pixels.height,
            pixels: pixels.rgba.clone(),
        });
    }
    if let Some(own) = crate::look::picture(reference) {
        return Ok(own);
    }
    match fetch_file_image(resolver, reference) {
        Ok(image) => {
            crate::look::had(reference);
            Ok(image)
        }
        Err(failure) => crate::look::instead_of(reference, failure.transient).ok_or(failure),
    }
}

fn fetch_file_image(resolver: &AssetResolver, reference: &AssetRef) -> Result<Image, Failure> {
    let failed = |err: AssetError| Failure::resolving(reference, &err);

    let mut asset = resolver.resolve(reference).map_err(failed)?;
    if let Some(inner) = wrapped_image(&asset) {
        decal_stand_in(reference, &inner)?;
        asset = resolver.resolve(&inner).map_err(failed)?;
    }
    image(reference, &asset)
}

/// Whether the decal model `reference` resolved to may be followed to
/// `inner`, the image it wraps: only for the catalogue decal standing in for
/// a shipped file (see `rbx_assets`' stand-ins). A place's own decal id where
/// an image id was meant is refused, as a real client refuses it ("Asset
/// type does not match requested type"), and the warning names the image id
/// to use instead.
pub(crate) fn decal_stand_in(reference: &AssetRef, inner: &AssetRef) -> Result<(), Failure> {
    if matches!(reference, AssetRef::Native(_)) {
        return Ok(());
    }
    Err(Failure {
        warning: format!(
            "{} is a decal, not an image, and Roblox does not load it here; its image is {}",
            describe(reference),
            inner.uri()
        ),
        transient: false,
    })
}

/// An image asset decoded for the editor (Properties' size and preview):
/// tightly packed RGBA8, top row first.
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Resolves and decodes `uri` the way the viewport does: the shared disk
/// cache first, so an image a load already fetched costs no download, then
/// the network, a decal id followed to the image it wraps.
pub fn decode_image_uri(uri: &str) -> Result<DecodedImage, String> {
    let reference = AssetRef::parse(uri).map_err(|err| err.to_string())?;
    // The caller already names the asset; the warning's own lead-in
    // (`asset 1: asset 1 was not found`) would say it twice.
    let lead_in = format!("{}: ", describe(&reference));
    let image = fetch_image(&resolver()?, &reference).map_err(|failure| {
        match failure.warning.strip_prefix(&lead_in) {
            Some(rest) => rest.to_owned(),
            None => failure.warning,
        }
    })?;
    Ok(DecodedImage {
        width: image.width,
        height: image.height,
        pixels: image.pixels,
    })
}

/// Decodes what `reference` resolved to, after [`wrapped_image`]'s hop,
/// which is the caller's, since only it knows how to fetch the inner one.
pub(crate) fn image(reference: &AssetRef, asset: &rbx_assets::Asset) -> Result<Image, Failure> {
    let decoded = decode_image(asset).map_err(|err| Failure::resolving(reference, &err))?;

    let (width, height) = decoded.dimensions();
    Ok(Image {
        width,
        height,
        pixels: decoded.into_raw(),
    })
}

fn fetch_mesh(
    resolver: &AssetResolver,
    reference: &AssetRef,
) -> Result<rbx_mesh::SkinnedMesh, Failure> {
    if let Some(rbx_dom::editable::Editable::Mesh(source)) = crate::textures::editable_of(reference)
    {
        return Ok(editable_mesh(&source.triangles()));
    }
    let asset = resolver
        .resolve(reference)
        .map_err(|err| Failure::resolving(reference, &err))?;
    mesh(reference, &asset.bytes)
}

/// An `EditableMesh`'s triangles as a mesh asset would load: a vertex per
/// corner, the bounds over all of them.
pub(crate) fn editable_mesh(triangles: &rbx_dom::editable::Triangles) -> rbx_mesh::SkinnedMesh {
    let corner = |i: usize| rbx_mesh::Vertex {
        position: triangles.positions[i],
        normal: triangles.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
        uv: triangles.uvs.get(i).copied().unwrap_or_default(),
        color: triangles.colors.get(i).map_or([u8::MAX; 4], |c| {
            c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        }),
    };
    let vertices: Vec<rbx_mesh::Vertex> = (0..triangles.positions.len()).map(corner).collect();
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for vertex in &vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.position[axis]);
            max[axis] = max[axis].max(vertex.position[axis]);
        }
    }
    if vertices.is_empty() {
        (min, max) = ([0.0; 3], [0.0; 3]);
    }
    let count = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
    rbx_mesh::SkinnedMesh::from(rbx_mesh::Mesh {
        version: (2, 0),
        vertices,
        indices: (0..count).collect(),
        lods: Vec::new(),
        bounds: rbx_mesh::Aabb { min, max },
    })
}

pub(crate) fn mesh(reference: &AssetRef, bytes: &[u8]) -> Result<rbx_mesh::SkinnedMesh, Failure> {
    // The bytes are on disk by now, so a parse that fails would fail again.
    rbx_mesh::parse_skinned(bytes).map_err(|err| Failure {
        warning: format!("{}: {err}", describe(reference)),
        transient: false,
    })
}

/// The bytes `uri` names, the way a load gets them: the shared disk cache
/// first, then the network (the Open Cloud key when anonymous delivery
/// refuses). For the editor's sound preview.
pub fn asset_bytes(uri: &str) -> Result<Vec<u8>, String> {
    let reference = AssetRef::parse(uri).map_err(|err| err.to_string())?;
    resolver()?
        .resolve(&reference)
        .map(|asset| asset.bytes)
        .map_err(|err| format!("{}: {err}", describe(&reference)))
}

fn fetch_bytes(resolver: &AssetResolver, reference: &AssetRef) -> Result<Vec<u8>, Failure> {
    resolver
        .resolve(reference)
        .map(|asset| asset.bytes)
        .map_err(|err| Failure {
            warning: match quiet_miss(reference, &err) {
                true => String::new(),
                false => err.to_string(),
            },
            transient: transient(&err),
        })
}

/// A face file one of Roblox's own family JSONs names but no content
/// package ships (`BuilderSans.json` lists an `ExtraBold` the Studio
/// packages leave out). The text falls back to the family's nearest face
/// that does exist (see `load::resolve_fonts`), so the miss is nobody's to
/// fix and is not reported. Its `Failure` carries an empty warning.
fn quiet_miss(reference: &AssetRef, err: &AssetError) -> bool {
    matches!(err, AssetError::NativeFileNotFound(_))
        && matches!(reference, AssetRef::Native(path) if path.starts_with("fonts/"))
}

fn progress(label: &str, done: usize, total: usize) {
    eprint!("\rrbxview: {label} {done}/{total}");
}

pub(crate) fn describe(reference: &AssetRef) -> String {
    match reference {
        AssetRef::Id(id) => format!("asset {id}"),
        AssetRef::Native(path) => format!("rbxasset://{path}"),
        AssetRef::Thumb(_) => "thumbnail reference".to_string(),
        AssetRef::Empty => "empty reference".to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        /// Why [`resolver`] should fail on this thread, while a
        /// [`ResolverFailure`] is alive.
        static FORCED_FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    pub(crate) fn forced_failure() -> Option<String> {
        FORCED_FAILURE.with(|failure| failure.borrow().clone())
    }

    /// Stands in for a machine on which no resolver can be built (an
    /// unwritable cache directory, say) without touching the real one:
    /// thread-local, so every other test still resolves for real, and lifted
    /// when dropped. `load_with` builds the resolver on the calling thread,
    /// before its workers start, which is what makes a thread-local enough.
    pub(crate) struct ResolverFailure;

    impl ResolverFailure {
        pub(crate) fn new(message: &str) -> Self {
            FORCED_FAILURE.with(|failure| *failure.borrow_mut() = Some(message.to_string()));
            ResolverFailure
        }
    }

    impl Drop for ResolverFailure {
        fn drop(&mut self) {
            FORCED_FAILURE.with(|failure| *failure.borrow_mut() = None);
        }
    }

    fn image(alpha: u8) -> Image {
        Image {
            width: 1,
            height: 1,
            pixels: vec![10, 20, 30, alpha],
        }
    }

    /// Measured in a real client: an `ImageLabel` naming a decal id draws
    /// nothing and its preload fails, "Asset type does not match requested
    /// type". The catalogue decal standing in for a shipped file is still
    /// followed to its image.
    #[test]
    fn a_decal_id_is_refused_but_a_stand_in_decal_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AssetCache::new(Some(dir.path().to_path_buf())).unwrap();
        let decal = br#"<roblox version="4"><Item class="Decal" referent="RBX0"><Properties><Content name="Texture"><url>rbxassetid://2</url></Content></Properties></Item></roblox>"#;
        // A 1x1 white RGBA PNG.
        let png = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x09, 0xfb, 0x03, 0xfd, 0x2a, 0x86,
            0xe3, 0x8a, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        cache.put_native("textures/standin.png", decal).unwrap();
        let fetcher = rbx_assets::MemoryFetcher::new();
        fetcher.insert(1, decal.to_vec());
        fetcher.insert(2, png.to_vec());
        let native = NativeContent::new(dir.path().join("packages"));
        let resolver = AssetResolver::new(cache, Box::new(fetcher), native);

        let refused = fetch_image(&resolver, &AssetRef::Id(1)).unwrap_err();
        assert_eq!(
            refused.warning,
            "asset 1 is a decal, not an image, and Roblox does not load it here; its image is rbxassetid://2"
        );
        assert!(!refused.transient);
        let stand_in = AssetRef::Native("textures/standin.png".into());
        assert_eq!(fetch_image(&resolver, &stand_in).map(|i| i.width), Ok(1));
    }

    #[test]
    fn only_a_non_opaque_pixel_makes_an_image_translucent() {
        assert!(!image(255).has_alpha());
        assert!(image(254).has_alpha());
        assert!(image(0).has_alpha());
    }

    #[test]
    fn alpha_is_read_from_the_fourth_byte_of_every_pixel() {
        // Three opaque pixels whose colour bytes include 0: only the alpha
        // lanes may be inspected.
        let opaque = Image {
            width: 3,
            height: 1,
            pixels: vec![0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
        };
        assert!(!opaque.has_alpha());
    }

    #[test]
    fn every_reference_kind_describes_itself_without_a_url() {
        assert_eq!(describe(&AssetRef::Id(42)), "asset 42");
        assert_eq!(
            describe(&AssetRef::Native("sky/sun.jpg".to_string())),
            "rbxasset://sky/sun.jpg"
        );
        assert!(!describe(&AssetRef::Thumb("id=1".to_string())).contains("id=1"));
    }

    #[test]
    fn an_empty_reference_list_needs_no_cache_and_no_network() {
        assert!(load_images(&[]).is_empty());
    }

    #[test]
    fn only_a_native_font_file_missing_from_its_package_is_quiet() {
        let missing = AssetError::NativeFileNotFound("x".into());
        let face = AssetRef::Native("fonts/BuilderSans-ExtraBold.otf".into());
        assert!(quiet_miss(&face, &missing));
        assert!(!quiet_miss(
            &AssetRef::Native("textures/a.png".into()),
            &missing
        ));
        assert!(!quiet_miss(&face, &AssetError::Empty));
    }

    fn permanent(warning: &str) -> Failure {
        Failure {
            warning: warning.to_string(),
            transient: false,
        }
    }

    #[test]
    fn load_with_keeps_every_warning_against_its_reference() {
        let references = vec![AssetRef::Id(1), AssetRef::Id(2)];
        let results = load_with(
            "things",
            &references,
            |_resolver, reference| match reference {
                AssetRef::Id(1) => Ok(1u32),
                _ => Err(permanent(&format!("{}: boom", describe(reference)))),
            },
        );

        assert_eq!(results.get(&AssetRef::Id(1)), Some(&Ok(1)));
        assert_eq!(
            results.get(&AssetRef::Id(2)),
            Some(&Err(permanent("asset 2: boom")))
        );
        assert_eq!(results.len(), 2);
    }

    // The line between "ask again next load" and "remembered for good" is
    // whether the answer is about this machine or about the asset, see
    // `Failure`. `TestPlace.rbxl` names a `SpawnLocation.png` its content
    // package does not hold, and each ask is a 200 ms package scan.
    #[test]
    fn only_a_failure_of_the_machine_is_transient() {
        assert!(transient(&AssetError::Cache(
            rbx_assets::CacheError::NoCacheDir
        )));
        assert!(transient(&AssetError::Network("timed out".to_string())));
        assert!(transient(&AssetError::Fetch(FetchError::Other {
            id: 1,
            message: "rate limited".to_string(),
        })));

        assert!(!transient(&AssetError::Fetch(FetchError::NotFound(1))));
        assert!(!transient(&AssetError::Fetch(FetchError::Refused {
            id: 1,
            message: "HTTP 403".to_string(),
        })));
        assert!(!transient(&AssetError::NativeFileNotFound(
            "textures/SpawnLocation.png".to_string()
        )));
        assert!(!transient(&AssetError::ImageDecode("bad".to_string())));
    }

    fn http(status: u16) -> CloudError {
        CloudError::Http {
            status,
            url: "https://example.com/x".to_string(),
        }
    }

    #[test]
    fn a_404_from_the_cloud_is_not_found_and_everything_else_is_other() {
        assert!(matches!(fetch_error(7, http(404)), FetchError::NotFound(7)));
        assert!(matches!(fetch_error(7, http(410)), FetchError::NotFound(7)));

        let down = CloudError::Transport("connection reset".to_string());
        assert!(matches!(
            fetch_error(7, down),
            FetchError::Other { id: 7, .. }
        ));
    }

    // The keyed route's refusals: a 403 means this key does not cover the
    // asset, and the next load asks with the same key. A 429 or a 5xx got
    // through `rbx_cloud`'s retries and is still the moment's fault.
    #[test]
    fn a_verdict_on_the_request_is_permanent_and_an_outage_is_not() {
        for status in [400, 401, 403, 409, 422] {
            assert!(
                matches!(
                    fetch_error(7, http(status)),
                    FetchError::Refused { id: 7, .. }
                ),
                "HTTP {status} should be final"
            );
        }

        for status in [408, 500, 502, 503] {
            assert!(
                matches!(
                    fetch_error(7, http(status)),
                    FetchError::Other { id: 7, .. }
                ),
                "HTTP {status} should be worth asking again"
            );
        }

        let limited = CloudError::RateLimited {
            retry_after: Some(5),
        };
        assert!(matches!(
            fetch_error(7, limited),
            FetchError::Other { id: 7, .. }
        ));
    }

    // The one failure that is nobody's in particular has to be somebody's
    // to be seen: a caller looks results up by the references it asked with.
    #[test]
    fn a_resolver_that_cannot_be_built_fails_every_reference_with_its_message() {
        let _failure = ResolverFailure::new("cache dir is a file");
        let references = [AssetRef::Id(1), AssetRef::Id(2)];

        let results = load_with::<u32>("things", &references, |_resolver, _reference| Ok(0));

        assert_eq!(results.len(), 2);
        for reference in &references {
            assert_eq!(
                results.get(reference),
                Some(&Err(Failure {
                    warning: "rbxview: no things (cache dir is a file)".to_string(),
                    transient: true,
                }))
            );
        }
    }

    #[test]
    fn load_with_returns_nothing_for_an_empty_reference_list() {
        let results = load_with::<u32>("things", &[], |_resolver, _reference| Ok(0));
        assert!(results.is_empty());
    }
}
