use crate::service::ServiceStatus;

/// Renders the current statuses in the Prometheus text exposition format
/// (version 0.0.4): a `service_up` gauge and a `service_checks_total` counter.
pub fn render(statuses: &[ServiceStatus]) -> String {
    let mut out = String::new();

    out.push_str("# HELP service_up 1 if the systemd service is active, 0 otherwise.\n");
    out.push_str("# TYPE service_up gauge\n");
    for status in statuses {
        out.push_str(&format!(
            "service_up{{name=\"{}\"}} {}\n",
            escape_label(&status.name),
            u8::from(status.active),
        ));
    }

    out.push_str("# HELP service_checks_total Number of polls performed for the service.\n");
    out.push_str("# TYPE service_checks_total counter\n");
    for status in statuses {
        out.push_str(&format!(
            "service_checks_total{{name=\"{}\"}} {}\n",
            escape_label(&status.name),
            status.check_count,
        ));
    }

    out
}

/// Prometheus label values must escape backslashes, double quotes, and newlines.
/// Service names come from user config, so we can't assume they're clean.
fn escape_label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_both_metric_families() {
        let statuses = vec![
            ServiceStatus {
                name: "sshd".to_string(),
                active: true,
                check_count: 3,
            },
            ServiceStatus {
                name: "cron".to_string(),
                active: false,
                check_count: 3,
            },
        ];

        let text = render(&statuses);

        assert!(text.contains("# TYPE service_up gauge\n"));
        assert!(text.contains("service_up{name=\"sshd\"} 1\n"));
        assert!(text.contains("service_up{name=\"cron\"} 0\n"));
        assert!(text.contains("# TYPE service_checks_total counter\n"));
        assert!(text.contains("service_checks_total{name=\"sshd\"} 3\n"));
    }

    #[test]
    fn escapes_label_values() {
        assert_eq!(escape_label(r#"a"b\c"#), r#"a\"b\\c"#);
    }
}
