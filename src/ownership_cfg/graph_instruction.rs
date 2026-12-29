fn instruction_event(instruction: &OwnershipInstruction) -> Option<&OwnershipEvent> {
    match instruction {
        OwnershipInstruction::Event(event) => Some(event),
        OwnershipInstruction::Operation(_) => None,
    }
}
