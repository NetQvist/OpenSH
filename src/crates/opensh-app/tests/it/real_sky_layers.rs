//! Real-data test for the data's clear-weather cloud layer and the sea's reflection of the
//! sky (`documentation/rendering/weather.md`, "Clouds from the data";
//! `documentation/rendering/sky.md`, "Sky from the data"): every set names three cloud
//! textures; stock's clear-weather one is fully transparent (no layer), OAE's and GWX's
//! carry clouds in their alpha; every region's dome carries a reflection picture of the
//! sky picture's size. Ignored by default; run with
//! `cargo test -p opensh-app --release --test it real_sky_layers:: -- --ignored --nocapture`.

use opensh_app::{clouds, sky_data};
use opensh_render::weather::{thin_cloud_map, thin_cloud_mean};
use opensh_world::SeaRegion;

#[test]
#[ignore]
fn real_sky_layers_clear_clouds_and_sea_reflection() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let paths = clouds::texture_paths(&vfs);
        assert!(paths.iter().all(Option::is_some), "[{label}] {paths:?}");
        let maps = clouds::load_map(&vfs);
        assert!(maps.deck.is_some(), "[{label}] deck");
        let thin = maps.thin.as_ref().expect("clear-weather texture");
        let mean = thin_cloud_mean(&thin_cloud_map(Some(thin)));
        let max = thin.pixels.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
        println!(
            "[{label}] clear-weather layer {}x{}: alpha max {max}, mean {:?}",
            thin.width, thin.height, mean
        );
        if label == "stock" {
            assert_eq!(mean, None, "[stock] the clear layer is empty");
        } else {
            let m = mean.expect("clouds in the clear layer");
            assert!((0.001..0.2).contains(&m), "[{label}] mean alpha {m}");
        }
        for region in [
            SeaRegion::Atlantic,
            SeaRegion::Mediterranean,
            SeaRegion::Arctic,
        ] {
            let mut sky = sky_data::DataSky::load(&vfs, region).expect("data sky");
            let images = sky.take_images().expect("images");
            let r = images.reflection.as_ref().expect("reflection picture");
            assert_eq!(
                (r.width, r.height),
                (images.picture.width, images.picture.height),
                "[{label}] {region:?}"
            );
        }
    }
}
