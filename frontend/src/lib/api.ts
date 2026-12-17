// Singurul punct de contact cu backend-ul Rust.
import { invoke } from "@tauri-apps/api/core";
import type {
  DesignForces, ElementReport, LoadDuration, MaterialEntry, MemberDesign, MemberReport, Action,
} from "./types";

export const listMaterials = () => invoke<MaterialEntry[]>("list_materials");

export const checkMemberForces = (member: MemberDesign, forces: DesignForces, duration: LoadDuration) =>
  invoke<MemberReport>("check_member_forces", { member, forces, duration });

export const checkElementWithActions = (member: MemberDesign, actions: Action[], forces: DesignForces[]) =>
  invoke<ElementReport>("check_element_with_actions", { input: { member, actions, forces } });

import type { BeamAnalysis, BeamElement, RoofShape, SnowCaseLoad, SnowSite } from "./types";

export const analyzeBeam = (element: BeamElement, actions: Action[], snow: SnowSite | null) =>
  invoke<BeamAnalysis>("analyze_beam", { input: { element, actions, snow } });

export const roofSnow = (site: SnowSite, roof: RoofShape) => invoke<SnowCaseLoad[]>("roof_snow", { site, roof });
