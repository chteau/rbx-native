//! What Studio 0.749 added to the API, as a game script sees it. Every
//! expected line is what a Script printed in a real Studio 0.749 Play
//! server (2026-12-02); most of the new members are there but not switched
//! on yet, and say so.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

fn lines(server: &str) -> Vec<String> {
    let mut session = Session::new(place(server)).expect("the place runs");
    session.start();
    session.run_for(0.2);
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, output)| output.lines().to_vec())
        .collect()
}

#[test]
fn new_properties_read_back_studios_defaults() {
    let out = lines(
        r#"
local a = Instance.new("Atmosphere")
print(a.StartDistance)
a.StartDistance = 40
print(a.StartDistance)
a.StartDistance = -5
print(a.StartDistance)
local pe = Instance.new("ParticleEmitter")
print(pe.WarpEnabled, pe.DetailEnabled, pe.WarpContent.Uri, pe.DetailContent.Uri)
print(pe.BaseWarpStrength.Keypoints[1].Value, pe.WarpSize.Keypoints[2].Value, pe.WarpRotSpeed.Max)
pe.WarpEnabled = true
print(pe.WarpEnabled)
local pe2 = Instance.new("ParticleEmitter2D")
print(pe2.WarpEnabled, pe2.AlphaErosion.Keypoints[1].Value)
print(Instance.new("AudioRecorder").Layout)
local c = Instance.new("TextChatCommand")
print(c.DeliverMessage, c.MatchMode)
"#,
    );
    assert_eq!(
        out,
        [
            "0",
            "40",
            "0",
            // Studio 0.751 ships new default textures (0.749 had
            // 109051681185542 and 122825750317644).
            "false false rbxassetid://136564188360271 rbxassetid://114817445425875",
            "1 1 0",
            "true",
            "false 0",
            "Enum.AudioChannelLayout.Stereo",
            "false Enum.TextChatCommandMatchMode.StartsWith",
        ]
    );
}

#[test]
fn an_animation_player_takes_calls_but_never_plays() {
    let out = lines(
        r#"
local ap = Instance.new("AnimationPlayer")
print(ap.AutoPlay, ap.Enabled, ap.Loop, ap.Speed, ap.TimePosition, ap.IsPlaying)
ap.AnimationContent = Content.fromUri("rbxassetid://507766388")
ap.Parent = workspace
ap:Play()
print(ap.IsPlaying, ap.TimePosition)
ap:Pause()
ap:Stop()
print(typeof(ap.Ended), typeof(ap.Stopped))
print(pcall(ap.GetParameter, ap, "x"))
print(pcall(ap.SetParameter, ap, "x", 1))
"#,
    );
    assert_eq!(
        out,
        [
            "true true true 1 0 false",
            "false 0",
            "RBXScriptSignal RBXScriptSignal",
            "false AnimationPlayer:GetParameter is not available yet!",
            "false AnimationPlayer:SetParameter is not available yet!",
        ]
    );
}

#[test]
fn members_not_switched_on_refuse_in_studios_words() {
    let out = lines(
        r#"
local acp = game:GetService("AnimationClipProvider")
print(pcall(acp.GetAnimatedImageClipsAsync, acp, Content.fromUri("rbxassetid://1")))
print(pcall(Instance.new("InputBinding").Recalibrate, Instance.new("InputBinding")))
local qs = game:GetService("QueueService")
print(pcall(qs.GetStandardQueue, qs, "q"))
local sp = game:GetService("StarterPlayer")
print(pcall(sp.GetLoadCharacterLayeredClothing, sp))
local assets = game:GetService("AssetService")
print(pcall(assets.GetComposedDecalLayers, assets, Instance.new("Decal")))
print(pcall(function() return game:GetService("StarterGui").InteractionMode end))
print(pcall(function() game:GetService("StarterGui").InteractionMode = Enum.UIInteractionMode.VirtualCursor end))
local acs = game:GetService("AvatarCreationService")
print(pcall(acs.ClearMockSelfieInput, acs))
print(pcall(function() return workspace.ReplicateInstanceDestroySetting end))
"#,
    );
    assert_eq!(
        out,
        [
            "false AnimatedImage is not enabled",
            "false InputBinding:Recalibrate() is not enabled",
            "false QueueService is not enabled.",
            "false The current thread cannot call 'GetLoadCharacterLayeredClothing' (lacking capability PluginOrOpenCloud)",
            "false The current thread cannot call 'GetComposedDecalLayers' (lacking capability PluginOrOpenCloud)",
            "false The current thread cannot read 'InteractionMode' (lacking capability PluginOrOpenCloud)",
            "false The current thread cannot write 'InteractionMode' (lacking capability PluginOrOpenCloud)",
            "false The current thread cannot call 'ClearMockSelfieInput' (lacking capability InternalTest)",
            "false ReplicateInstanceDestroySetting is not a valid member of Workspace \"Workspace\"",
        ]
    );
}

#[test]
fn the_new_classes_stay_out_of_reach() {
    let out = lines(
        r#"
for _, class in { "CustomFaceControls", "NavigationLink", "NavigationService", "QueueMessage", "ScriptDiagnosticsService" } do
	print(pcall(Instance.new, class))
end
print(game:GetService("NavigationService"), game:GetService("DataModelChangeLogService"), game:FindService("ScriptDiagnosticsService"))
print(Enum.TextChatCommandMatchMode.WholeWord.Value, Enum.UIInteractionMode.VirtualCursor.Value, Enum.KeyCode.Gravity.Value)
"#,
    );
    assert_eq!(
        out,
        [
            "false The current thread cannot create 'CustomFaceControls' (lacking capability RobloxScript)",
            "false The current thread cannot create 'NavigationLink' (lacking capability InternalTest)",
            "false Unable to create an Instance of type \"NavigationService\"",
            "false Unable to create an Instance of type \"QueueMessage\"",
            "false Unable to create an Instance of type \"ScriptDiagnosticsService\"",
            "nil nil nil",
            "2 2 1075",
        ]
    );
}
