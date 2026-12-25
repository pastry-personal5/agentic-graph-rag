//! AI backends, task assignments, and the rules that decide whether a task can
//! run. Settings and job workers share these rules. Nothing here contacts a
//! provider: the desktop adapter turns alt-ai answers into [`Support`].

mod backend;
mod preferences;
mod profile;
mod task;

pub use backend::*;
pub use preferences::*;
pub use profile::*;
pub use task::*;

/// The qualified profiles that storage freezes when it creates work. The AI
/// adapter resolves them from the owner's preferences.
pub trait ProfileSnapshots: Send + Sync {
    /// The encoded photo title and description profile, if one is qualified.
    fn describe_snapshot(&self) -> Option<String>;
    /// The encoded video title and description profile, if qualified.
    fn video_snapshot(&self) -> Option<String>;
    /// The encoded graph extraction profile, if one is qualified.
    fn analysis_snapshot(&self) -> Option<String>;
    /// Whether the qualified graph extraction backend is metered.
    fn analysis_metered(&self) -> Option<bool>;
    /// The encoded Review profile, if one is qualified.
    fn review_snapshot(&self) -> Option<String>;
    /// Whether the qualified Review backend is metered.
    fn review_metered(&self) -> Option<bool>;
    /// The encoded profile that places labels in concepts, if one is qualified.
    fn concepts_snapshot(&self) -> Option<String>;
    /// Whether the qualified backend for concepts is metered.
    fn concepts_metered(&self) -> Option<bool>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::{
        path::{Path, PathBuf},
        time::Duration,
    };

    fn codex(id: &str, alias: &str) -> Backend {
        Backend {
            alias: alias.into(),
            profile_home: "/Users/owner/.codex".into(),
            ..Backend::new(id.into(), Kind::Codex)
        }
    }

    #[test]
    fn accepts_only_ollama_endpoints_on_this_mac() {
        for (host, port, endpoint) in [
            ("127.0.0.1", "8186", "http://127.0.0.1:8186"),
            (" 127.0.0.2 ", " 11434 ", "http://127.0.0.2:11434"),
            ("::1", "8186", "http://[::1]:8186"),
            ("[::1]", "1", "http://[::1]:1"),
            ("LocalHost", "65535", "http://localhost:65535"),
        ] {
            assert_eq!(ollama_endpoint(host, port).as_deref(), Ok(endpoint));
            let (host, port) = endpoint_parts(endpoint);
            assert_eq!(ollama_endpoint(&host, &port).as_deref(), Ok(endpoint));
        }
        assert_eq!(
            endpoint_parts("http://[::1]:8186"),
            ("::1".into(), "8186".into())
        );
        for (host, port, error) in [
            (" ", "8186", EndpointError::HostEmpty),
            ("192.168.1.5", "8186", EndpointError::HostNotLocal),
            ("example.com", "8186", EndpointError::HostNotLocal),
            ("0.0.0.0", "8186", EndpointError::HostNotLocal),
            ("127.0.0.1", "0", EndpointError::PortInvalid),
            ("127.0.0.1", "65536", EndpointError::PortInvalid),
            ("127.0.0.1", "", EndpointError::PortInvalid),
            ("127.0.0.1", "81a", EndpointError::PortInvalid),
        ] {
            assert_eq!(ollama_endpoint(host, port), Err(error), "{host}:{port}");
        }
    }

    #[test]
    fn new_ollama_settings_start_a_new_revision() {
        let mut preferences = Preferences::default();
        let row = Backend {
            alias: "local".into(),
            ..Backend::new("o".into(), Kind::Ollama)
        };
        preferences.put_backend(row.clone());
        preferences.put_backend(Backend {
            endpoint: "http://127.0.0.1:11434".into(),
            ..row.clone()
        });
        assert_eq!(preferences.backends[0].revision, 2);
        preferences.put_backend(Backend {
            think: true,
            ..preferences.backends[0].clone()
        });
        assert_eq!(preferences.backends[0].revision, 3);
        preferences.assign(Task::Answer, "o");
        preferences.set_model(Task::Answer, "qwen3.6:35b-a3b", None);
        let all = [Task::Answer];
        let profile = resolve(&preferences, Task::Answer, Support::Supported, &all).unwrap();
        assert!(profile.think);
        assert_eq!(profile.endpoint, "http://127.0.0.1:11434");
    }

    fn luna(efforts: &[Effort], default: Option<Effort>) -> ModelDescriptor {
        ModelDescriptor {
            id: "gpt-5.6-luna".into(),
            display_name: Some("Luna".into()),
            efforts: efforts.into(),
            local_efforts: None,
            default_effort: default,
        }
    }

    #[test]
    fn describes_every_type_once() {
        let codes: std::collections::BTreeSet<_> =
            Kind::ALL.iter().map(|kind| kind.code()).collect();
        assert_eq!(codes.len(), Kind::ALL.len());
        for kind in Kind::ALL {
            let spec = kind.spec();
            assert_eq!(Kind::parse(spec.code), Some(kind));
            assert!(!spec.label.is_empty());
            assert_eq!(
                Backend::new("x".into(), kind).endpoint.is_empty(),
                spec.endpoint.is_none()
            );
        }
        assert_eq!(
            Kind::ALL.map(|kind| kind.spec().label),
            [
                "Codex App Server - Remote",
                "Claude Code print mode - Remote",
                "Ollama native chat - Local",
                "oMLX Chat Completions - Local",
            ]
        );
        assert_eq!(Kind::parse("qwen_acp"), None);
        let omlx = Backend::new("m".into(), Kind::Omlx);
        assert_eq!(
            (omlx.endpoint.as_str(), omlx.think, omlx.grants),
            ("http://127.0.0.1:8196", false, Grants::default())
        );
        assert!(!Kind::Omlx.has_grants() && Kind::Omlx.pinned_model().is_none());
    }

    #[test]
    fn accepts_only_loopback_ip_addresses_for_omlx() {
        for (host, port, endpoint) in [
            ("127.0.0.1", "8196", "http://127.0.0.1:8196"),
            (" 127.0.0.2 ", "1", "http://127.0.0.2:1"),
            ("[::1]", "65535", "http://[::1]:65535"),
        ] {
            assert_eq!(omlx_endpoint(host, port).as_deref(), Ok(endpoint));
        }
        for (host, port, error) in [
            ("localhost", "8196", EndpointError::HostNotIp),
            ("LocalHost", "8196", EndpointError::HostNotIp),
            ("", "8196", EndpointError::HostEmpty),
            ("192.168.1.5", "8196", EndpointError::HostNotLocal),
            ("example.com", "8196", EndpointError::HostNotLocal),
            ("127.0.0.1", "0", EndpointError::PortInvalid),
            ("127.0.0.1", "65536", EndpointError::PortInvalid),
        ] {
            assert_eq!(omlx_endpoint(host, port), Err(error), "{host}:{port}");
        }
    }

    #[test]
    fn validates_aliases() {
        let others = ["Main", "claude"];
        assert_eq!(alias_error("a_B-9", others), None);
        assert_eq!(alias_error(&"x".repeat(32), others), None);
        assert_eq!(alias_error("", others), Some(AliasError::Empty));
        assert_eq!(
            alias_error("two words", others),
            Some(AliasError::Characters)
        );
        assert_eq!(alias_error("é", others), Some(AliasError::Characters));
        assert_eq!(alias_error("a.b", others), Some(AliasError::Characters));
        assert_eq!(
            alias_error(&"x".repeat(33), others),
            Some(AliasError::TooLong)
        );
        assert_eq!(alias_error("MAIN", others), Some(AliasError::Duplicate));
    }

    #[test]
    fn validates_profile_homes_and_call_limits() {
        let home = Path::new("/Users/owner");
        assert_eq!(
            profile_home("~/My Codex", home),
            Ok(PathBuf::from("/Users/owner/My Codex"))
        );
        assert_eq!(profile_home("/a b", home), Ok(PathBuf::from("/a b")));
        assert_eq!(profile_home("", home), Err(HomeError::Empty));
        assert_eq!(profile_home("codex", home), Err(HomeError::Relative));
        assert_eq!(profile_home("~codex", home), Err(HomeError::Relative));

        assert_eq!(Throttle::parse("auto"), Some(Throttle::Auto));
        assert_eq!(Throttle::parse(" 0 "), Some(Throttle::Off));
        assert_eq!(Throttle::parse("3600"), Some(Throttle::Seconds(3600)));
        for text in ["", "-1", "1.5", "3601", "Auto"] {
            assert_eq!(Throttle::parse(text), None, "{text}");
        }
        assert_eq!(
            Throttle::Auto.pause(Duration::from_secs(9)),
            Duration::from_millis(4500)
        );
        assert_eq!(Throttle::Seconds(5).code(), "5");
        assert_eq!(call_limit("1"), Ok(1));
        assert_eq!(call_limit("10000000"), Ok(MAX_CALL_LIMIT));
        assert_eq!(call_limit("0"), Err(CallLimitError::Range));
        assert_eq!(call_limit("10000001"), Err(CallLimitError::Range));
        assert_eq!(call_limit("99999999999"), Err(CallLimitError::Range));
        for text in ["1.5", "ten", "", "-1", "1e3"] {
            assert_eq!(call_limit(text), Err(CallLimitError::Number), "{text}");
        }
    }

    #[test]
    fn couples_permissions_and_clears_them_on_profile_changes() {
        let off = Grants::default();
        assert_eq!(
            off.with_run_commands(true),
            Grants {
                read_files: true,
                run_commands: true
            }
        );
        assert_eq!(off.with_run_commands(true).with_read_files(false), off);
        assert!(
            off.with_read_files(true)
                .with_run_commands(false)
                .read_files
        );
        let read = off.with_read_files(true);
        assert!(read.covers(Grants {
            read_files: true,
            run_commands: false
        }));
        assert!(!read.covers(off.with_run_commands(true)));

        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.set_grants("a", off.with_run_commands(true));
        let mut renamed = preferences.backends[0].clone();
        renamed.alias = "renamed".into();
        preferences.put_backend(renamed.clone());
        assert_eq!(preferences.backends[0].grants, off.with_run_commands(true));
        assert_eq!(preferences.backends[0].revision, 1);

        let mut moved = renamed;
        moved.profile_home = "/Users/owner/other".into();
        preferences.put_backend(moved);
        assert_eq!(preferences.backends[0].grants, off);
        assert_eq!(preferences.backends[0].revision, 2);

        preferences.set_grants("a", off.with_read_files(true));
        let claude = preferences.backends[0].with_kind(Kind::ClaudeCode);
        preferences.put_backend(claude);
        assert_eq!(preferences.backends[0].grants, off);
        assert_eq!(preferences.backends[0].revision, 3);

        let ollama = preferences.backends[0].with_kind(Kind::Ollama);
        assert_eq!(ollama.endpoint, OLLAMA_ENDPOINT);
        preferences.put_backend(ollama);
        preferences.set_grants("a", off.with_read_files(true));
        assert_eq!(preferences.backends[0].grants, off);
    }

    #[test]
    fn assignments_follow_backend_and_model_choices() {
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(codex("b", "spare"));
        let listed = [
            luna(&[Effort::Low, Effort::High], Some(Effort::High)),
            ModelDescriptor {
                id: "plain".into(),
                display_name: None,
                efforts: vec![],
                local_efforts: None,
                default_effort: None,
            },
        ];
        preferences.assign(Task::BuildTriples, "a");
        preferences.set_model(Task::BuildTriples, "gpt-5.6-luna", Some(&listed));
        assert_eq!(
            preferences.assignment(Task::BuildTriples).effort,
            Some(Effort::High)
        );
        preferences.set_effort(Task::BuildTriples, Effort::Low);
        preferences.set_model(Task::BuildTriples, "gpt-5.6-luna", Some(&listed));
        assert_eq!(
            preferences.assignment(Task::BuildTriples).effort,
            Some(Effort::Low)
        );
        preferences.set_model(Task::BuildTriples, "plain", Some(&listed));
        assert_eq!(preferences.assignment(Task::BuildTriples).effort, None);

        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", Some(&listed));
        preferences.assign(Task::Answer, "b");
        preferences.set_model(Task::Answer, "gpt-5.6-luna", Some(&listed));

        preferences.assign_all("a");
        let photo = preferences.assignment(Task::PhotoDescription);
        assert_eq!(
            (photo.model.as_deref(), photo.effort),
            (Some("gpt-5.6-luna"), Some(Effort::High))
        );
        assert_eq!(preferences.assignment(Task::Answer).model, None);
        for task in Task::ALL {
            assert_eq!(preferences.assignment(task).backend.as_deref(), Some("a"));
        }

        // Renaming keeps the ID, so the assignment follows the new alias.
        let mut renamed = preferences.backends[0].clone();
        renamed.alias = "renamed".into();
        preferences.put_backend(renamed);
        assert_eq!(
            candidate(&preferences, Task::PhotoDescription)
                .unwrap()
                .backend,
            "a"
        );
        preferences.remove_backend("a");
        assert_eq!(
            candidate(&preferences, Task::PhotoDescription),
            Err(WaitReason::BackendRemoved)
        );
    }

    #[test]
    fn reports_unlisted_and_incomplete_codex_choices() {
        let assignment = |model: Option<&str>, effort| Assignment {
            backend: Some("a".into()),
            model: model.map(Into::into),
            effort,
            effort_explicit: false,
        };
        let models = Ok(vec![luna(&[Effort::Low], Some(Effort::Low))]);
        let check =
            |model, effort| listed(Task::PhotoDescription, &assignment(model, effort), &models);
        assert_eq!(check(Some("gpt-5.6-luna"), Some(Effort::Low)), Ok(()));
        assert_eq!(check(None, None), Err(WaitReason::ChooseModel));
        assert_eq!(
            check(Some("gpt-5.6-luna"), None),
            Err(WaitReason::ChooseEffort)
        );
        assert_eq!(
            check(Some("retired"), Some(Effort::Low)),
            Err(WaitReason::ModelNotListed)
        );
        assert_eq!(
            check(Some("gpt-5.6-luna"), Some(Effort::High)),
            Err(WaitReason::EffortNotListed)
        );
        assert_eq!(
            listed(
                Task::PhotoDescription,
                &assignment(Some("x"), None),
                &Err(ListError::Unavailable)
            ),
            Err(WaitReason::ModelList(ListError::Unavailable))
        );
    }

    #[test]
    fn declares_one_shape_per_task_and_type() {
        assert_eq!(Task::ALL.len(), 6);
        for kind in Kind::ALL {
            assert_eq!(
                Task::VideoDescription.shape(kind),
                (kind != Kind::ClaudeCode).then_some(Shape::Image {
                    media_type: "image/png",
                    schema: kind == Kind::Codex
                })
            );
            assert_eq!(Task::Answer.needs(), Grants::default());
        }
        assert_eq!(
            Task::PhotoDescription.shape(Kind::Codex),
            Some(Shape::Image {
                media_type: "image/png",
                schema: true
            })
        );
        assert_eq!(
            Task::ReviewTriples.shape(Kind::Ollama),
            Some(Shape::Image {
                media_type: "image/jpeg",
                schema: false
            })
        );
        assert_eq!(
            Task::Answer.shape(Kind::ClaudeCode),
            Some(Shape::Text { schema: false })
        );
        assert_eq!(
            Task::BuildTriples.shape(Kind::Ollama),
            Some(Shape::Text { schema: false })
        );
        assert_eq!(
            Task::BuildTriples.shape(Kind::Omlx),
            Some(Shape::Text { schema: true })
        );
        assert_eq!(
            Task::PhotoDescription.shape(Kind::Omlx),
            Some(Shape::Image {
                media_type: "image/png",
                schema: false
            })
        );
    }

    #[test]
    fn counts_the_describe_categories_that_may_be_metered() {
        let both = [Task::PhotoDescription, Task::VideoDescription];
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(Backend::new("local".into(), Kind::Omlx));
        assert_eq!(metered_categories(&preferences, &both), 2, "no backend yet");
        for task in both {
            preferences.assign(task, "local");
            preferences.set_model(task, "vision", None);
        }
        assert_eq!(metered_categories(&preferences, &both), 0);
        preferences.assign(Task::VideoDescription, "a");
        preferences.set_model(Task::VideoDescription, "gpt-5.6-luna", None);
        assert_eq!(metered_categories(&preferences, &both), 1);
    }

    #[test]
    fn resolves_each_task_to_its_assigned_profile() {
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(Backend {
            alias: "claude".into(),
            ..Backend::new("c".into(), Kind::ClaudeCode)
        });
        preferences.assign(Task::ReviewTriples, "a");
        preferences.set_model(Task::ReviewTriples, "gpt-5.6-luna", None);
        preferences.set_effort(Task::ReviewTriples, Effort::Low);
        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", None);
        preferences.set_effort(Task::PhotoDescription, Effort::High);
        preferences.assign(Task::Answer, "c");

        // The deterministic test backend: supported and enabled for every task.
        let all = Task::ALL;
        let title = resolve(&preferences, Task::ReviewTriples, Support::Supported, &all).unwrap();
        assert_eq!(
            (
                title.backend.as_str(),
                title.model.as_str(),
                title.effort.clone()
            ),
            ("a", "gpt-5.6-luna", Some(Effort::Low))
        );
        let description = resolve(
            &preferences,
            Task::PhotoDescription,
            Support::Supported,
            &all,
        )
        .unwrap();
        assert_eq!(description.effort, Some(Effort::High));
        let answer = resolve(&preferences, Task::Answer, Support::Supported, &all).unwrap();
        assert_eq!(
            (answer.kind, answer.model.as_str(), answer.effort),
            (Kind::ClaudeCode, "claude-sonnet-4-6", None)
        );

        // A resolved profile is a snapshot.
        preferences.set_effort(Task::ReviewTriples, Effort::High);
        preferences.remove_backend("a");
        assert_eq!(title.effort, Some(Effort::Low));
        assert_eq!(title.revision, 1);

        assert!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Supported,
                ENABLED_TASKS
            )
            .is_ok()
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Unsupported(Unsupported::ProviderVersion),
                &all
            ),
            Err(WaitReason::Unsupported(Unsupported::ProviderVersion))
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Unknown(Unknown::Expired),
                &all
            ),
            Err(WaitReason::Unknown(Unknown::Expired))
        );
        assert_eq!(
            resolve(&preferences, Task::BuildTriples, Support::Supported, &all),
            Err(WaitReason::ChooseBackend)
        );
        preferences.assign(Task::VideoDescription, "c");
        preferences.put_backend(codex("a", "main"));
        assert_eq!(
            candidate(&preferences, Task::VideoDescription),
            Err(WaitReason::VideoFrames)
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::VideoDescription,
                Support::Supported,
                &all
            ),
            Err(WaitReason::VideoFrames)
        );
        preferences.assign(Task::VideoDescription, "a");
        assert_eq!(
            candidate(&preferences, Task::VideoDescription),
            Err(WaitReason::ChooseModel)
        );
        preferences.assign(Task::BuildTriples, "a");
        assert_eq!(
            resolve(&preferences, Task::BuildTriples, Support::Supported, &all),
            Err(WaitReason::ChooseModel)
        );
    }

    #[test]
    fn a_new_backend_type_drops_the_old_types_effort() {
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.assign(Task::Answer, "a");
        preferences.set_model(Task::Answer, "gpt-5.6-luna", None);
        preferences.set_effort(Task::Answer, Effort::ExtraHigh);
        let claude = preferences.backends[0].with_kind(Kind::ClaudeCode);
        preferences.put_backend(claude);
        assert_eq!(candidate(&preferences, Task::Answer).unwrap().effort, None);
        // An assignment migrated from schema 6 can hold one that was never explicit.
        preferences
            .assignments
            .get_mut(&Task::Answer)
            .unwrap()
            .effort = Some(Effort::Medium);
        assert_eq!(candidate(&preferences, Task::Answer).unwrap().effort, None);
    }

    #[test]
    fn task_thinking_overrides_the_shared_backend_and_inheritance_can_be_restored() {
        let mut preferences = Preferences::default();
        let mut backend = Backend::new("local".into(), Kind::Omlx);
        backend.think = true;
        preferences.put_backend(backend.clone());
        for task in [Task::PhotoDescription, Task::VideoDescription] {
            preferences.assign(task, "local");
            preferences.set_model(task, "Qwen4-35B:preset", None);
        }
        preferences.set_effort(Task::PhotoDescription, Effort::Off);
        preferences.set_effort(Task::VideoDescription, Effort::Low);
        let photo = candidate(&preferences, Task::PhotoDescription).unwrap();
        let video = candidate(&preferences, Task::VideoDescription).unwrap();
        assert!(!photo.think && video.think);
        assert_eq!(photo.effort, Some(Effort::Off));
        backend.think = false;
        preferences.put_backend(backend);
        assert!(
            candidate(&preferences, Task::VideoDescription)
                .unwrap()
                .think
        );
        preferences.inherit_effort(Task::VideoDescription);
        assert!(
            !candidate(&preferences, Task::VideoDescription)
                .unwrap()
                .think
        );
        assert_eq!(
            candidate(&preferences, Task::VideoDescription)
                .unwrap()
                .effort,
            Some(Effort::High)
        );
    }

    #[test]
    fn a_backend_that_can_act_keeps_web_search_off() {
        let mut preferences = Preferences {
            web_search: true,
            ..Preferences::default()
        };
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(codex("b", "other"));
        assert!(preferences.searches_web());
        preferences.assign(Task::BuildTriples, "a");
        // Only the backend that analyzes counts.
        preferences.set_grants("b", Grants::default().with_run_commands(true));
        assert!(preferences.searches_web());
        preferences.set_grants("a", Grants::default().with_read_files(true));
        assert_eq!(preferences.web_search_blocked().unwrap().alias, "main");
        assert!(!preferences.searches_web());
        preferences.set_grants("a", Grants::default());
        assert!(preferences.searches_web());
        preferences.web_search = false;
        assert!(!preferences.searches_web());
    }

    #[test]
    fn validates_stored_preferences() {
        let mut preferences = Preferences {
            call_limit: 42,
            throttle: Throttle::Auto,
            parallel_requests: 4,
            ..Preferences::default()
        };
        preferences.put_backend(codex("a", "main"));
        preferences.set_grants("a", Grants::default().with_read_files(true));
        preferences.put_backend(Backend {
            alias: "local".into(),
            ..Backend::new("o".into(), Kind::Ollama)
        });
        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", None);
        preferences.set_effort(Task::PhotoDescription, Effort::ExtraHigh);
        preferences.assign(Task::Answer, "gone");

        let value = json!({
            "call_limit": 42,
            "throttle": "auto",
            "parallel_requests": 4,
            "backends": [
                {"id": "a", "alias": "main", "type": Kind::Codex.code(), "revision": 1,
                 "profile_home": "/Users/owner/.codex", "endpoint": "", "think": false,
                 "read_files": true, "run_commands": false},
                {"id": "o", "alias": "local", "type": Kind::Ollama.code(), "revision": 1,
                 "profile_home": "", "endpoint": OLLAMA_ENDPOINT, "think": false,
                 "read_files": false, "run_commands": false},
            ],
            "assignments": {
                "photo_description": {"backend": "a", "model": "gpt-5.6-luna", "effort": Effort::ExtraHigh.code(), "effort_explicit": true},
                "answer": {"backend": "gone", "model": null, "effort": null},
            },
        });
        assert_eq!(Preferences::from_value(&value), Some(preferences));

        let changed = |edit: &dyn Fn(&mut Value)| {
            let mut value = value.clone();
            edit(&mut value);
            Preferences::from_value(&value)
        };
        let rejected: [&dyn Fn(&mut Value); 11] = [
            &|v| v["call_limit"] = json!(0),
            &|v| v["throttle"] = json!("3601"),
            &|v| v["parallel_requests"] = json!(0),
            &|v| v["parallel_requests"] = json!(5),
            &|v| _ = v.as_object_mut().unwrap().remove("throttle"),
            &|v| v["backends"][1]["alias"] = json!("MAIN"),
            &|v| v["backends"][1]["read_files"] = json!(true),
            &|v| v["backends"][0]["think"] = json!(true),
            &|v| _ = v["backends"][1].as_object_mut().unwrap().remove("think"),
            &|v| v["assignments"]["photo_description"]["effort"] = json!("invalid"),
            &|v| v["assignments"]["unknown"] = json!({}),
        ];
        for edit in rejected {
            assert_eq!(changed(edit), None);
        }
        let omlx = changed(&|v| {
            v["backends"][1]["type"] = json!(Kind::Omlx.code());
            v["backends"][1]["think"] = json!(true);
        });
        assert!(omlx.is_some_and(|loaded| loaded.backends[1].think));
    }
}
