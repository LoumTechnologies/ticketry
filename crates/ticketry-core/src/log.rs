use tracing::{Event, Subscriber};
use tracing_subscriber::{layer::Context, Layer};

/// Formats tracing events as single-line XML to stderr.
///
/// Each log line looks like:
///   <log level="INFO" target="ticketry_cli" ts="2024-01-01T00:00:00Z"><message>text</message></log>
pub struct XmlLogLayer;

struct XmlVisitor {
    message: String,
    fields: String,
}

impl tracing::field::Visit for XmlVisitor {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let escaped = xml_escape(value);
        if field.name() == "message" {
            self.message = escaped;
        } else {
            self.fields.push_str(&format!(
                "<field name=\"{}\">{}</field>",
                field.name(),
                escaped
            ));
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.record_str(field, &value.to_string());
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.record_str(field, &value.to_string());
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.record_str(field, &value.to_string());
    }
}

impl<S: Subscriber> Layer<S> for XmlLogLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        // Wall-clock time at emission, not tracing's internal event timestamp (fine for CLI usage).
        let ts = chrono::Utc::now().to_rfc3339();
        let level = meta.level().as_str();
        let target = xml_escape(meta.target());

        let mut visitor = XmlVisitor {
            message: String::new(),
            fields: String::new(),
        };
        event.record(&mut visitor);

        let msg_xml = if visitor.message.is_empty() {
            String::new()
        } else {
            format!("<message>{}</message>", visitor.message)
        };

        eprintln!(
            "<log level=\"{level}\" target=\"{target}\" ts=\"{ts}\">{msg_xml}{}</log>",
            visitor.fields
        );
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn init(verbose: bool) {
    use tracing_subscriber::filter::LevelFilter;
    use tracing_subscriber::prelude::*;

    let level = if verbose {
        LevelFilter::DEBUG
    } else {
        LevelFilter::INFO
    };

    tracing_subscriber::registry()
        .with(XmlLogLayer.with_filter(level))
        .init();
}
