struct PlantedLife;
impl PlantedLife {
    /// ```compile_fail //~ refused-for-a-reason
    /// PlantedLife.ends();
    /// ```
    fn ends(self) {}
}
