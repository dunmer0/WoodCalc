// Singurul punct de contact cu backend-ul Rust.
import { invoke } from "./invoke";
import type {
  DesignForces, ElementReport, LoadDuration, MaterialEntry, MemberDesign, MemberReport, Action,
} from "./types";

export const listMaterials = () => invoke<MaterialEntry[]>("list_materials");

export const checkMemberForces = (member: MemberDesign, forces: DesignForces, duration: LoadDuration) =>
  invoke<MemberReport>("check_member_forces", { member, forces, duration });

export const checkElementWithActions = (member: MemberDesign, actions: Action[], forces: DesignForces[], fire: FireDesign | null = null) =>
  invoke<ElementReport>("check_element_with_actions", { input: { member, actions, forces, fire } });

/** Verificarea la foc cu eforturile din gruparea de incendiu date direct */
export const checkMemberFire = (member: MemberDesign, fire: FireDesign, forces: DesignForces) =>
  invoke<FireReport>("check_member_fire", { member, fire, forces });

import type { FireDesign, FireReport, BeamAnalysis, BeamElement, RoofAnalysis, RoofSpec, TrussAnalysis, TrussSpec, RoofShape, SeismicSite, SnowCaseLoad, SnowSite, WindRoof, WindSite, ZoneWind } from "./types";

export const analyzeBeam = (element: BeamElement, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null = null) =>
  invoke<BeamAnalysis>("analyze_beam", { input: { element, actions, snow, wind, seismic } });

export const analyzeRoof = (roof: RoofSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null = null) =>
  invoke<RoofAnalysis>("analyze_roof", { input: { ...roof, actions, snow, wind, seismic } });

export const roofWindZones = (site: WindSite, roof: WindRoof, alphaDeg: number, area: number) =>
  invoke<ZoneWind[]>("roof_wind_zones", { site, roof, alphaDeg, area });

export const roofSnow = (site: SnowSite, roof: RoofShape) => invoke<SnowCaseLoad[]>("roof_snow", { site, roof });

export const analyzeTruss = (truss: TrussSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null = null) =>
  invoke<TrussAnalysis>("analyze_truss", { input: { ...truss, actions, snow, wind, seismic } });

import type { JointActionForces, JointCase, JointReport, JointSpec } from "./types";

export const analyzeJoint = (spec: JointSpec, actions: Action[], forces: JointActionForces[], direct: JointCase[]) =>
  invoke<JointReport>("analyze_joint", { input: { spec, actions, forces, direct } });

import type { FloorAnalysis, WallAnalysis } from "./types";

export const analyzeFloor = (input: Record<string, unknown>) => invoke<FloorAnalysis>("analyze_floor", { input });
export const analyzeWall = (input: Record<string, unknown>) => invoke<WallAnalysis>("analyze_wall", { input });

import type { ConnectorCase, ConnectorReport, ConnectorSpec } from "./types";

export const analyzeConnector = (spec: ConnectorSpec, actions: Action[], forces: number[][], direct: ConnectorCase[]) =>
  invoke<ConnectorReport>("analyze_connector", { input: { spec, actions, forces, direct } });

import type { BuildingSeismic, MassSource, SeismicWallIn } from "./types";
export const analyzeBuildingSeismic = (
  site: SeismicSite, masses: MassSource[], walls: SeismicWallIn[],
  period: { height: number | null; stiffness_x: number | null; stiffness_y: number | null; t_c: number | null } | null = null,
) => invoke<BuildingSeismic>("analyze_building_seismic", { input: { site, masses, walls, ...(period ?? {}) } });

import type { NmAxis, NmDiagram } from "./types";
export const nmDiagram = (member: MemberDesign, duration: LoadDuration, axis: NmAxis, otherMoment = 0) =>
  invoke<NmDiagram>("nm_diagram", { member, duration, axis, otherMoment });
