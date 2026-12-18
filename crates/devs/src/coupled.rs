use crate::model::{Atomic, Port};

/// Handle of a component inside the coupled model that created it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Child(usize);

/// Coupled model `N = <X, Y, D, {M_d}, EIC, EOC, IC>` of Classic DEVS.
///
/// Components are atomic or coupled models. The three coupling kinds connect the model's own input
/// ports to components (EIC), components to each other (IC) and components to the model's own
/// output ports (EOC). Inputs and outputs of the root model are not connected to anything.
pub struct Coupled<M> {
    components: Vec<Component<M>>,
    couplings: Vec<Coupling>,
}

enum Component<M> {
    Atomic(Box<dyn Atomic<M>>),
    Coupled(Coupled<M>),
}

#[derive(Clone, Copy)]
enum Endpoint {
    Boundary(Port),
    Component(Child, Port),
}

struct Coupling {
    from: Endpoint,
    to: Endpoint,
}

impl<M: 'static> Default for Coupled<M> {
    fn default() -> Self {
        Self {
            components: Vec::new(),
            couplings: Vec::new(),
        }
    }
}

impl<M: 'static> Coupled<M> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_atomic(&mut self, model: impl Atomic<M>) -> Child {
        self.components.push(Component::Atomic(Box::new(model)));
        Child(self.components.len() - 1)
    }

    pub fn add_coupled(&mut self, model: Coupled<M>) -> Child {
        self.components.push(Component::Coupled(model));
        Child(self.components.len() - 1)
    }

    /// Internal coupling (IC): output `out` of `from` feeds input `input` of `to`.
    pub fn couple(&mut self, from: Child, out: Port, to: Child, input: Port) {
        assert_ne!(from, to, "DEVS forbids coupling a component to itself");
        self.couplings.push(Coupling {
            from: Endpoint::Component(from, out),
            to: Endpoint::Component(to, input),
        });
    }

    /// External input coupling (EIC): this model's input `input` feeds `to`.
    pub fn couple_input(&mut self, input: Port, to: Child, child_input: Port) {
        self.couplings.push(Coupling {
            from: Endpoint::Boundary(input),
            to: Endpoint::Component(to, child_input),
        });
    }

    /// External output coupling (EOC): output `out` of `from` leaves through this model's output
    /// `output`.
    pub fn couple_output(&mut self, from: Child, out: Port, output: Port) {
        self.couplings.push(Coupling {
            from: Endpoint::Component(from, out),
            to: Endpoint::Boundary(output),
        });
    }

    /// Flattens the hierarchy into its atomic models and one routing table.
    ///
    /// This is closure under coupling: every coupled model behaves like the network of its atomic
    /// leaves, so the simulator routes each output straight to its final receivers instead of
    /// passing it level by level. Atomic models are numbered in depth-first insertion order.
    pub(crate) fn flatten(self) -> Flat<M> {
        let mut flat = Flat {
            models: Vec::new(),
            routes: Vec::new(),
        };
        self.flatten_into(&mut flat);
        flat
    }

    fn flatten_into(self, flat: &mut Flat<M>) -> Interface {
        let interfaces: Vec<Interface> = self
            .components
            .into_iter()
            .map(|component| match component {
                Component::Atomic(model) => {
                    flat.models.push(model);
                    flat.routes.push(Vec::new());
                    Interface::Atomic(flat.models.len() - 1)
                }
                Component::Coupled(coupled) => coupled.flatten_into(flat),
            })
            .collect();

        let mut own = Interface::Coupled {
            inputs: Vec::new(),
            outputs: Vec::new(),
        };
        for coupling in self.couplings {
            match (coupling.from, coupling.to) {
                (Endpoint::Component(from, out), Endpoint::Component(to, input)) => {
                    for source in interfaces[from.0].sources(out) {
                        for target in interfaces[to.0].targets(input) {
                            flat.connect(source, target);
                        }
                    }
                }
                (Endpoint::Boundary(input), Endpoint::Component(to, child_input)) => {
                    own.add_inputs(input, interfaces[to.0].targets(child_input));
                }
                (Endpoint::Component(from, out), Endpoint::Boundary(output)) => {
                    own.add_outputs(output, interfaces[from.0].sources(out));
                }
                (Endpoint::Boundary(_), Endpoint::Boundary(_)) => {
                    unreachable!("the builder never couples a boundary to a boundary")
                }
            }
        }
        own
    }
}

/// Atomic model and port at one end of a flattened route.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Target {
    pub model: usize,
    pub port: Port,
}

/// The atomic models of a flattened coupled model and where their outputs go.
pub(crate) struct Flat<M> {
    pub models: Vec<Box<dyn Atomic<M>>>,
    /// `routes[model][out_port]` lists every receiver of that output port.
    pub routes: Vec<Vec<Vec<Target>>>,
}

impl<M> Flat<M> {
    fn connect(&mut self, source: Target, target: Target) {
        let ports = &mut self.routes[source.model];
        let port = source.port as usize;
        if ports.len() <= port {
            ports.resize_with(port + 1, Vec::new);
        }
        if !ports[port].contains(&target) {
            ports[port].push(target);
        }
    }
}

/// What a flattened component looks like from its parent: which atomic ports receive its inputs
/// and which atomic ports produce its outputs.
enum Interface {
    Atomic(usize),
    Coupled {
        inputs: Vec<(Port, Target)>,
        outputs: Vec<(Port, Target)>,
    },
}

impl Interface {
    fn targets(&self, input: Port) -> Vec<Target> {
        match self {
            Interface::Atomic(model) => vec![Target {
                model: *model,
                port: input,
            }],
            Interface::Coupled { inputs, .. } => select(inputs, input),
        }
    }

    fn sources(&self, output: Port) -> Vec<Target> {
        match self {
            Interface::Atomic(model) => vec![Target {
                model: *model,
                port: output,
            }],
            Interface::Coupled { outputs, .. } => select(outputs, output),
        }
    }

    fn add_inputs(&mut self, port: Port, targets: Vec<Target>) {
        if let Interface::Coupled { inputs, .. } = self {
            inputs.extend(targets.into_iter().map(|target| (port, target)));
        }
    }

    fn add_outputs(&mut self, port: Port, sources: Vec<Target>) {
        if let Interface::Coupled { outputs, .. } = self {
            outputs.extend(sources.into_iter().map(|source| (port, source)));
        }
    }
}

fn select(entries: &[(Port, Target)], port: Port) -> Vec<Target> {
    entries
        .iter()
        .filter(|(p, _)| *p == port)
        .map(|(_, target)| *target)
        .collect()
}
