//! Neural networks in the format ONNX.

/// The library that runs the networks, and the folder with what they have learned.
#[derive(Clone)]
pub struct Models {
    environment: ort::environment::Environment,
    weights: String,
    graphics: bool,
    /// Where ONNX Runtime keeps the device of the plugin for Metal, or why there is none.
    #[cfg(target_os = "macos")]
    metal: Result<usize, scoregen_core::message::Message>,
    task: std::sync::Arc<crate::task::Task>,
    /// What is used in place of something learned: its name in the graphs, and the values.
    instead: Option<(&'static str, std::sync::Arc<ort::value::DynValue>)>,
}

macro_rules! graphs {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../graphs/", $name, ".onnx")))),*]
    };
}

/// What the networks calculate. They hold nothing learned, only its places in the files that the authors publish.
const GRAPHS: &[(&str, &[u8])] = graphs![
    "bars",
    "bars_encoder_5",
    "bars_encoder_card_5",
    "beats",
    "instruments",
    "piano",
    "piano_touch",
    "piano_windows",
    "song_decoder",
    "song_decoder_card",
    "song_encoder_0",
    "song_encoder_1",
    "song_encoder_2",
    "song_encoder_3",
    "song_encoder_4",
    "song_encoder_5",
    "song_encoder_card_0",
    "song_encoder_card_1",
    "song_encoder_card_2",
    "song_encoder_card_3",
    "song_encoder_card_4",
    "song_encoder_card_5",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Device {
    /// The graphics card when there is a usable one.
    Graphics,
    Processor,
}

/// How DirectML goes through a network.
#[derive(Clone, Copy, PartialEq)]
enum Operations {
    /// Faster for networks that are run many times.
    Joined,
    /// Joined, a large network keeps all it works out on the way at once: gigabytes, which spill out of a card that others
    /// use too and make it many times slower.
    Single,
}

pub struct Network<'a> {
    /// None only after a failure on the card that the processor could not make up for.
    session: Option<ort::session::Session>,
    models: &'a Models,
    /// What the processor can run when the card fails.
    spare: Option<&'static [u8]>,
    device: Device,
}

fn graph(name: &str) -> &'static [u8] {
    let found = GRAPHS.iter().find(|g| g.0 == name);
    found.expect("the names are written in the code").1
}

/// The error where no card is wanted or there is none, which is no failure of a card.
pub(crate) const NO_CARD: &str = "error.no-card";

pub(crate) fn words(error: impl std::fmt::Display) -> scoregen_core::message::Message {
    scoregen_core::message::Message::with("error.use-model", error)
}

/// The plugin has to lie beside the library.
#[cfg(target_os = "macos")]
fn metal(
    environment: &ort::environment::Environment,
    library: &std::path::Path,
) -> Result<usize, scoregen_core::message::Message> {
    let devices = || environment.devices().map(|d| ort::AsPointer::ptr(&d).addr());
    // ONNX Runtime has an older provider of the same name, which makes mistakes.
    let others: Vec<_> = devices().collect();
    let plugin = std::path::absolute(library.with_file_name("libonnxruntime_providers_webgpu.dylib")).map_err(words)?;
    environment.register_ep_library("webgpu", plugin).map_err(words)?;
    devices()
        .find(|d| !others.contains(d))
        .ok_or_else(|| words("no device for WebGPU"))
}

impl Models {
    /// There can be one in a process. Without `graphics` everything runs on the processor.
    pub fn new(
        library: &std::path::Path,
        weights: &std::path::Path,
        graphics: bool,
    ) -> Result<Self, scoregen_core::message::Message> {
        let environment = ort::init_from(library)
            .map_err(words)?
            .with_telemetry(false)
            .build()
            .map_err(words)?;
        #[cfg(target_os = "macos")]
        let metal = if graphics {
            metal(&environment, library)
        } else {
            Err(NO_CARD.into())
        };
        Ok(Self {
            environment,
            weights: weights.to_str().ok_or_else(|| words(weights.display()))?.to_string(),
            graphics,
            #[cfg(target_os = "macos")]
            metal,
            task: std::sync::Arc::default(),
            instead: None,
        })
    }

    /// The same for an analysis that can be stopped.
    pub fn during(&self, task: &std::sync::Arc<crate::task::Task>) -> Self {
        Self {
            task: task.clone(),
            ..self.clone()
        }
    }

    /// The same with other values in place of something learned.
    pub(crate) fn instead(&self, name: &'static str, values: ort::value::DynValue) -> Self {
        Self {
            instead: Some((name, std::sync::Arc::new(values))),
            ..self.clone()
        }
    }

    /// Numbers that lie in a file of an author from this byte on.
    pub(crate) fn learned(
        &self,
        file: &str,
        place: u64,
        count: usize,
    ) -> Result<Vec<f32>, scoregen_core::message::Message> {
        use std::io::{Read, Seek};

        let mut bytes = vec![0; 4 * count];
        let mut file = std::fs::File::open(std::path::Path::new(&self.weights).join(file)).map_err(words)?;
        file.seek(std::io::SeekFrom::Start(place)).map_err(words)?;
        file.read_exact(&mut bytes).map_err(words)?;
        let (numbers, _) = bytes.as_chunks();
        Ok(numbers.iter().map(|n| f32::from_le_bytes(*n)).collect())
    }

    pub(crate) fn task(&self) -> &crate::task::Task {
        &self.task
    }

    /// Whether networks can be opened on a graphics card, without opening one.
    pub(crate) fn reach_card(&self) -> Result<(), scoregen_core::message::Message> {
        self.card_builder(Operations::Joined).map(|_| ())
    }

    fn builder(&self) -> Result<ort::session::builder::SessionBuilder, scoregen_core::message::Message> {
        let mut builder = ort::session::Session::builder(&self.environment)
            .map_err(words)?
            .with_config_entry("session.model_external_initializers_file_folder_path", &self.weights)
            .map_err(words)?;
        if let Some((name, values)) = &self.instead {
            builder = builder.with_external_initializer(name, values.clone()).map_err(words)?;
        }
        self.task.loads(&builder)?;
        Ok(builder)
    }

    pub fn open(&self, name: &str, device: Device) -> Result<Network<'_>, scoregen_core::message::Message> {
        let graph = graph(name);
        // Not every card can run every network, and the processor always can.
        let on_card =
            (self.graphics && device == Device::Graphics).then(|| self.on_graphics_card(graph, Operations::Joined));
        let on_processor = || Ok((self.on_processor(graph)?, Device::Processor));
        let (session, device) = match on_card {
            Some(on_card) => {
                let on_card = on_card.map(|session| (session, Device::Graphics));
                self.task.or_on_processor(on_card, on_processor)?
            }
            None => on_processor()?,
        };
        Ok(Network {
            session: Some(session),
            models: self,
            spare: Some(graph),
            device,
        })
    }

    /// For large networks that are written for a card and slow elsewhere.
    pub fn only_on_card(&self, name: &str) -> Result<Network<'_>, scoregen_core::message::Message> {
        if !self.graphics {
            return Err(NO_CARD.into());
        }
        Ok(Network {
            session: Some(self.on_graphics_card(graph(name), Operations::Single)?),
            models: self,
            spare: None,
            device: Device::Graphics,
        })
    }

    fn on_processor(&self, graph: &[u8]) -> Result<ort::session::Session, scoregen_core::message::Message> {
        // Otherwise ONNX Runtime keeps all the memory it ever took for as long as one result is left, and from the second
        // run on sets aside another block for all results at once. That is twice what the largest networks need.
        let provider = ort::ep::CPU::default().with_arena_allocator(false).build();
        let builder = self.builder()?.with_memory_pattern(false).map_err(words)?;
        let mut builder = builder
            .with_execution_providers([provider.error_on_failure()])
            .map_err(words)?;
        builder.commit_from_memory(graph).map_err(words)
    }

    fn on_graphics_card(
        &self,
        graph: &[u8],
        operations: Operations,
    ) -> Result<ort::session::Session, scoregen_core::message::Message> {
        self.card_builder(operations)?.commit_from_memory(graph).map_err(words)
    }

    /// Without a card in the machine, the error is `NO_CARD`.
    fn card_builder(
        &self,
        operations: Operations,
    ) -> Result<ort::session::builder::SessionBuilder, scoregen_core::message::Message> {
        let builder = self.any_card_builder(operations);
        builder.map_err(|error| crate::device::name().map_or(NO_CARD.into(), |_| error))
    }

    fn any_card_builder(
        &self,
        operations: Operations,
    ) -> Result<ort::session::builder::SessionBuilder, scoregen_core::message::Message> {
        #[cfg(windows)]
        let provider = ort::ep::DirectML::default()
            .with_performance_preference(ort::ep::directml::PerformancePreference::HighPerformance)
            .build();
        #[cfg(not(any(windows, target_os = "macos")))]
        let provider = ort::ep::CUDA::default().build();
        #[cfg(target_os = "macos")]
        let metal = self.metal.clone()?;
        // DirectML works only without these two.
        let builder = self.builder()?.with_memory_pattern(false).map_err(words)?;
        let builder = builder.with_parallel_execution(false).map_err(words)?;
        let single = if operations == Operations::Single { "1" } else { "0" };
        let builder = builder
            .with_config_entry("ep.dml.disable_graph_fusion", single)
            .map_err(words)?;
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_execution_providers([provider.error_on_failure()]);
        #[cfg(target_os = "macos")]
        let builder = {
            let mut devices = self.environment.devices();
            let device = devices.find(|d| ort::AsPointer::ptr(d).addr() == metal);
            builder.with_devices([device.ok_or_else(|| words("no device for WebGPU"))?], None)
        };
        builder.map_err(words)
    }
}

pub fn tensor<T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static>(
    shape: &[usize],
    values: Vec<T>,
) -> Result<ort::value::DynValue, scoregen_core::message::Message> {
    Ok(ort::value::Tensor::from_array((shape.to_vec(), values))
        .map_err(words)?
        .into_dyn())
}

pub fn values<T: ort::value::PrimitiveTensorElementType>(
    value: &ort::value::DynValue,
) -> Result<&[T], scoregen_core::message::Message> {
    value.try_extract_tensor::<T>().map(|(_, values)| values).map_err(words)
}

/// Graphics hardware can go wrong without an error.
fn are_finite<T: Copy + Into<f32>>(values: &[T]) -> bool {
    values.iter().all(|v| (*v).into().is_finite())
}

impl Network<'_> {
    pub fn device(&self) -> Device {
        self.device
    }

    /// Inputs and outputs are in the order of the file.
    pub fn run<const N: usize>(
        &mut self,
        inputs: [&ort::value::DynValue; N],
    ) -> Result<Vec<ort::value::DynValue>, scoregen_core::message::Message> {
        let result = self.attempt(inputs);
        let (Err(_), Device::Graphics, Some(spare)) = (&result, self.device, self.spare) else {
            return result;
        };
        // The card may have run out of memory.
        self.models.task.or_on_processor(result, || {
            // Both at once may be more than the memory holds.
            self.session = None;
            self.session = Some(self.models.on_processor(spare)?);
            self.device = Device::Processor;
            self.attempt(inputs)
        })
    }

    fn attempt<const N: usize>(
        &mut self,
        inputs: [&ort::value::DynValue; N],
    ) -> Result<Vec<ort::value::DynValue>, scoregen_core::message::Message> {
        let options = self.models.task.options()?;
        let session = self.session.as_mut().ok_or("error.no-answer")?;
        let outputs = session
            .run_with_options(inputs.map(ort::session::SessionInputValue::from), &*options)
            .map_err(words)?;
        let outputs: Vec<_> = outputs.into_iter().map(|(_, value)| value).collect();
        let wrong = |value| {
            values::<f32>(value).is_ok_and(|v| !are_finite(v))
                || values::<half::f16>(value).is_ok_and(|v| !are_finite(v))
        };
        if self.device == Device::Graphics && outputs.iter().any(wrong) {
            return Err("error.no-answer".into());
        }
        Ok(outputs)
    }
}

/// A network that is run on the graphics card over and over with what it returned the last time, all of which stays on
/// the card.
pub struct Loop {
    session: ort::session::Session,
    binding: ort::session::IoBinding,
    card: ort::memory::MemoryInfo<'static>,
    task: std::sync::Arc<crate::task::Task>,
}

impl Loop {
    /// `constant` and `first` are the names and values of the input that stays the same and of the one that is replaced
    /// by the output `kept` each time.
    pub fn new(
        models: &Models,
        name: &str,
        constant: (&str, &ort::value::DynValue),
        first: (&str, &ort::value::DynValue),
    ) -> Result<Self, scoregen_core::message::Message> {
        if !cfg!(windows) || !models.graphics {
            return Err(NO_CARD.into());
        }
        let session = models.on_graphics_card(graph(name), Operations::Joined)?;
        let mut binding = session.create_binding().map_err(words)?;
        binding.bind_input(constant.0, constant.1).map_err(words)?;
        binding.bind_input(first.0, first.1).map_err(words)?;
        let card = ort::memory::MemoryInfo::new(
            ort::memory::AllocationDevice::DIRECTML,
            0,
            ort::memory::AllocatorType::Device,
            ort::memory::MemoryType::Default,
        );
        Ok(Self {
            session,
            binding,
            card: card.map_err(words)?,
            task: models.task.clone(),
        })
    }

    /// Runs once and gives the output `answer` to `take`.
    pub fn step<T>(
        &mut self,
        inputs: &[(&str, ort::value::DynValue)],
        answer: &str,
        (kept, next): (&str, &str),
        take: impl FnOnce(&[f32]) -> T,
    ) -> Result<T, scoregen_core::message::Message> {
        for (name, value) in inputs {
            self.binding.bind_input(*name, value).map_err(words)?;
        }
        // Bound anew each time, or it would be written over while it is read.
        self.binding.bind_output_to_device(kept, &self.card).map_err(words)?;
        self.binding
            .bind_output_to_device(answer, &ort::memory::MemoryInfo::default())
            .map_err(words)?;
        let options = self.task.options()?;
        let mut outputs = self
            .session
            .run_binding_with_options(&self.binding, &options)
            .map_err(words)?;
        let (_, answers) = outputs[answer].try_extract_tensor::<f32>().map_err(words)?;
        // The state is not read, for it stays on the card. But the answers are worked out from it.
        if !are_finite(answers) {
            return Err("error.no-answer".into());
        }
        let found = take(answers);
        let state = outputs.remove(kept).ok_or("error.no-answer")?;
        drop(outputs);
        self.binding.bind_input(next, &state).map_err(words)?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_of_both_sizes_are_checked() {
        use half::f16;

        assert!(super::are_finite(&[0.0_f32, -1.0]));
        assert!(!super::are_finite(&[0.0_f32, f32::NAN]));
        assert!(super::are_finite(&[f16::ZERO, f16::MAX]));
        assert!(!super::are_finite(&[f16::ZERO, f16::NAN]));
        assert!(!super::are_finite(&[f16::NEG_INFINITY]));
    }
}
