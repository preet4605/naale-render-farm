use sculta_core::lighting::{PostSettings, PostTonemap};
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn post_sets_settings() {
    let mut s = Scene::new();
    let src = "post(exposure=1.5, tonemap=\"ACES\", bloom=0.4, vignette=0.25, grain=0.05, ao=0.6, ao_radius=0.8)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("post should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(
        s.lighting.post,
        Some(PostSettings {
            exposure: 1.5,
            tonemap: PostTonemap::Aces,
            bloom: 0.4,
            vignette: 0.25,
            grain: 0.05,
            ao: 0.6,
            ao_radius: 0.8,
        })
    );
}

#[test]
fn post_merges_keys() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "post(exposure=2.0, tonemap=\"reinhard\", ao=0.5)\n")
        .expect("first post");
    eval_script(&mut s, Dialect::Pipe, "post(bloom=0.75, grain=0.1)\n")
        .expect("second post");
    assert_eq!(
        s.lighting.post,
        Some(PostSettings {
            exposure: 2.0,
            tonemap: PostTonemap::Reinhard,
            bloom: 0.75,
            vignette: 0.0,
            grain: 0.1,
            ao: 0.5,
            ao_radius: 0.3,
        })
    );
}

#[test]
fn post_rejects_bad_values() {
    let bad_scripts = [
        "post(exposure=0.0)\n",
        "post(exposure=20.0)\n",
        "post(tonemap=\"filmic\")\n",
        "post(bloom=-0.1)\n",
        "post(bloom=2.5)\n",
        "post(vignette=1.5)\n",
        "post(grain=0.5)\n",
        "post(ao=1.1)\n",
        "post(ao_radius=0.001)\n",
        "post(ao_radius=6.0)\n",
        "post(unknown_key=1)\n",
    ];
    for src in bad_scripts {
        let mut s = Scene::new();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err(src);
        assert!(!err.is_empty());
        assert!(s.lighting.post.is_none(), "failed script should not set post: {src}");
    }
}

#[test]
fn post_rollback() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "post(exposure=1.25, bloom=0.3)\n")
        .expect("initial post");
    let expected = s.lighting.post;
    let err = eval_script(
        &mut s,
        Dialect::Pipe,
        "post(exposure=3.0)\npost(tonemap=\"invalid\")\n",
    )
    .expect_err("second post should fail and roll back");
    assert!(err.contains("tonemap"), "unexpected error: {err}");
    assert_eq!(s.lighting.post, expected, "scene.lighting.post must roll back on error");
}
