/**
 * Live2D Cubism-style Parametric Character Rig & Spring-Damper Physics Engine
 * Character: 小咲 (Saki) — Japanese Anime Junior High School Girl
 */

export type PetActionId =
  | 'idle'
  | 'walk'
  | 'wave'
  | 'poke'
  | 'nod'
  | 'jump'
  | 'study'
  | 'shy'
  | 'cheer'
  | 'sleepy'
  | 'spin'
  | 'starry'
  | 'concert'
  | 'drag';

export interface Live2DParams {
  // Core Live2D Cubism standard parameters
  ParamAngleX: number; // -30..30 head horizontal yaw
  ParamAngleY: number; // -30..30 head vertical pitch
  ParamAngleZ: number; // -30..30 head roll tilt
  ParamEyeLOpen: number; // 0..1
  ParamEyeROpen: number; // 0..1
  ParamEyeSmile: number; // 0..1 (^ ^ happy crescent eyes)
  ParamEyeStar: number; // 0..1 (golden star highlights)
  ParamEyeBallX: number; // -1..1 gaze X
  ParamEyeBallY: number; // -1..1 gaze Y
  ParamBrowLY: number; // -1..1
  ParamBrowRY: number; // -1..1
  ParamMouthOpenY: number; // 0..1
  ParamMouthForm: number; // -1..1 (-1 surprised/pout, 0 neutral, 1 happy smile)
  ParamCheek: number; // 0..1 blush intensity
  ParamBodyAngleX: number; // -15..15
  ParamBodyAngleZ: number; // -15..15
  ParamBreath: number; // 0..1
  // Rigged limb & prop parameters
  ParamArmL: number; // -1.2..1.5 arm lift/swing
  ParamArmR: number; // -1.2..1.5
  ParamElbowL: number; // -1..1 forearm bend
  ParamElbowR: number; // -1..1
  ParamLegL: number; // -1..1 walk/kick phase
  ParamLegR: number; // -1..1
  ParamHopY: number; // 0..24 vertical jump height (px)
  ParamSpinPhase: number; // 0..1 full 360 twirl
  ParamNotebook: number; // 0..1 mini vocab notebook visibility
  ParamAhogeBounce: number; // -1..1 antenna hair react
  // Physics outputs (Live2D Physics3 spring-damper)
  PhysHairFront: number; // -1..1
  PhysHairSideL: number; // -1..1
  PhysHairSideR: number; // -1..1
  PhysRibbon: number; // -1..1
  PhysSkirt: number; // -1..1
  PhysFacing: number; // -1 (left) .. 1 (right)
}

export interface PetParticle {
  id: number;
  kind: 'sparkle' | 'note' | 'heart' | 'zzz' | 'star';
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  size: number;
  color: string;
  rot: number;
}

class SpringNode {
  value = 0;
  velocity = 0;
  stiffness: number;
  damping: number;

  constructor(stiffness: number, damping: number) {
    this.stiffness = stiffness;
    this.damping = damping;
  }

  step(target: number, dt: number): number {
    const force = (target - this.value) * this.stiffness;
    this.velocity = (this.velocity + force * dt) * Math.exp(-this.damping * dt);
    this.value += this.velocity * dt;
    if (this.value > 1.8) this.value = 1.8;
    if (this.value < -1.8) this.value = -1.8;
    return this.value;
  }
}

export function createDefaultParams(): Live2DParams {
  return {
    ParamAngleX: 0,
    ParamAngleY: 0,
    ParamAngleZ: 0,
    ParamEyeLOpen: 1,
    ParamEyeROpen: 1,
    ParamEyeSmile: 0,
    ParamEyeStar: 0,
    ParamEyeBallX: 0,
    ParamEyeBallY: 0,
    ParamBrowLY: 0,
    ParamBrowRY: 0,
    ParamMouthOpenY: 0,
    ParamMouthForm: 0.45,
    ParamCheek: 0.22,
    ParamBodyAngleX: 0,
    ParamBodyAngleZ: 0,
    ParamBreath: 0,
    ParamArmL: 0,
    ParamArmR: 0,
    ParamElbowL: 0,
    ParamElbowR: 0,
    ParamLegL: 0,
    ParamLegR: 0,
    ParamHopY: 0,
    ParamSpinPhase: 0,
    ParamNotebook: 0,
    ParamAhogeBounce: 0,
    PhysHairFront: 0,
    PhysHairSideL: 0,
    PhysHairSideR: 0,
    PhysRibbon: 0,
    PhysSkirt: 0,
    PhysFacing: 1,
  };
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * Math.max(0, Math.min(1, t));
}

export class Live2DController {
  params: Live2DParams = createDefaultParams();
  particles: PetParticle[] = [];

  private time = 0;
  private action: PetActionId = 'idle';
  private actionElapsed = 0;
  private actionDuration = 0; // 0 = continuous
  private facingTarget = 1; // 1 = right, -1 = left
  private gazeTargetX = 0;
  private gazeTargetY = 0;
  private speaking = false;
  private dragImpulseX = 0;

  private nextBlinkAt = 2.6;
  private blinkTimer = -1;
  private particleSeq = 0;
  private lastParticleSpawn = 0;

  private hairFrontSpring = new SpringNode(95, 7.2);
  private hairSideLSpring = new SpringNode(68, 5.4);
  private hairSideRSpring = new SpringNode(72, 5.6);
  private ribbonSpring = new SpringNode(85, 6.0);
  private skirtSpring = new SpringNode(78, 5.8);
  private ahogeSpring = new SpringNode(130, 5.2);

  getAction(): PetActionId {
    return this.action;
  }

  setAction(next: PetActionId, durationSec = 0): void {
    this.action = next;
    this.actionElapsed = 0;
    this.actionDuration = durationSec;
    if (next === 'poke' || next === 'jump' || next === 'cheer' || next === 'starry' || next === 'concert') {
      this.spawnBurst(next);
    } else if (next === 'shy') {
      this.spawnParticle('heart', 108, 66, '#fb7185');
    }
  }

  setFacing(dir: 1 | -1): void {
    this.facingTarget = dir;
  }

  setGaze(nx: number, ny: number): void {
    this.gazeTargetX = Math.max(-1, Math.min(1, nx));
    this.gazeTargetY = Math.max(-1, Math.min(1, ny));
  }

  setSpeaking(isSpeaking: boolean): void {
    this.speaking = isSpeaking;
  }

  applyDragVelocity(vx: number): void {
    this.dragImpulseX = Math.max(-1.5, Math.min(1.5, vx * 0.065));
  }

  spawnParticle(kind: PetParticle['kind'], x: number, y: number, color: string): void {
    if (this.particles.length > 26) {
      this.particles.shift();
    }
    this.particles.push({
      id: ++this.particleSeq,
      kind,
      x: x + (Math.random() - 0.5) * 28,
      y: y + (Math.random() - 0.5) * 14,
      vx: (Math.random() - 0.5) * 18,
      vy: -20 - Math.random() * 20,
      life: 0,
      maxLife: 0.95 + Math.random() * 0.6,
      size: 6 + Math.random() * 4.5,
      color,
      rot: (Math.random() - 0.5) * 0.6,
    });
  }

  private spawnBurst(act: PetActionId): void {
    const cx = 108;
    if (act === 'poke') {
      this.spawnParticle('sparkle', cx - 22, 48, '#f59e0b');
      this.spawnParticle('heart', cx + 22, 44, '#fb7185');
    } else if (act === 'jump' || act === 'cheer') {
      this.spawnParticle('note', cx - 28, 52, '#3b82f6');
      this.spawnParticle('sparkle', cx + 28, 46, '#f59e0b');
      this.spawnParticle('note', cx + 10, 36, '#ec4899');
    } else if (act === 'starry' || act === 'concert') {
      this.spawnParticle('star', cx - 30, 48, '#fbbf24');
      this.spawnParticle('star', cx + 30, 44, '#f472b6');
      this.spawnParticle('sparkle', cx, 32, '#38bdf8');
      this.spawnParticle('note', cx - 16, 38, '#a855f7');
    }
  }

  update(rawDt: number): void {
    const dt = Math.min(0.05, Math.max(0.001, rawDt));
    this.time += dt;
    this.actionElapsed += dt;

    if (this.actionDuration > 0 && this.actionElapsed >= this.actionDuration) {
      this.action = 'idle';
      this.actionElapsed = 0;
      this.actionDuration = 0;
    }

    const t = this.time;
    const ae = this.actionElapsed;

    // Breathing rhythm
    const breath = 0.5 + 0.5 * Math.sin(t * 2.4);

    // Natural eye blink state machine
    let blinkFactor = 1;
    if (this.blinkTimer >= 0) {
      this.blinkTimer += dt;
      const blinkDur = 0.16;
      if (this.blinkTimer < blinkDur * 0.45) {
        blinkFactor = 1 - this.blinkTimer / (blinkDur * 0.45);
      } else if (this.blinkTimer < blinkDur) {
        blinkFactor = (this.blinkTimer - blinkDur * 0.45) / (blinkDur * 0.55);
      } else {
        this.blinkTimer = -1;
        this.nextBlinkAt = t + 2.4 + Math.random() * 3.4;
      }
    } else if (t >= this.nextBlinkAt) {
      this.blinkTimer = 0;
    }

    // Target pose defaults (idle)
    let angleX = this.gazeTargetX * 12 + Math.sin(t * 0.9) * 3.2;
    let angleY = this.gazeTargetY * 8 + Math.sin(t * 1.4) * 1.8;
    let angleZ = Math.sin(t * 1.15) * 3.2;
    let eyeL = blinkFactor;
    let eyeR = blinkFactor;
    let eyeSmile = 0;
    let eyeStar = 0;
    let ballX = this.gazeTargetX;
    let ballY = this.gazeTargetY;
    let browL = 0.05;
    let browR = 0.05;
    let mouthOpen = 0;
    let mouthForm = 0.45;
    let cheek = 0.22;
    let bodyX = Math.sin(t * 0.9) * 2.2;
    let bodyZ = Math.sin(t * 1.15) * 1.8;
    let armL = -0.04 + Math.sin(t * 2.4) * 0.04;
    let armR = -0.04 - Math.sin(t * 2.4) * 0.04;
    let elbowL = 0.12;
    let elbowR = 0.12;
    let legL = 0;
    let legR = 0;
    let hopY = 0;
    let spinPhase = 0;
    let notebook = 0;
    let ahogeTarget = Math.sin(t * 2.4) * 0.18;
    let extraSkirtTarget = 0;

    // Action overrides
    switch (this.action) {
      case 'walk': {
        const w = t * 7.8;
        const stride = Math.sin(w);
        legL = stride * 0.92;
        legR = -stride * 0.92;
        armL = -stride * 0.58;
        armR = stride * 0.58;
        elbowL = 0.35 + Math.max(0, -stride) * 0.25;
        elbowR = 0.35 + Math.max(0, stride) * 0.25;
        hopY = Math.abs(Math.cos(w)) * 4.2;
        bodyZ = stride * 4.5;
        angleZ = -stride * 3.5;
        angleX = 4;
        mouthForm = 0.65;
        cheek = 0.32;
        extraSkirtTarget = stride * 0.55;
        ahogeTarget = Math.cos(w * 2) * 0.55;
        break;
      }
      case 'wave': {
        const w = Math.sin(ae * 10.5);
        armR = 1.28;
        elbowR = 0.55 + w * 0.42;
        armL = -0.15;
        angleZ = 7 + w * 2.5;
        angleY = 3;
        eyeSmile = 0.35;
        mouthForm = 0.85;
        mouthOpen = 0.28 + Math.abs(w) * 0.18;
        cheek = 0.42;
        ahogeTarget = 0.45 + w * 0.35;
        break;
      }
      case 'poke': {
        const p = Math.min(1, ae / 0.35);
        const recoil = Math.sin(p * Math.PI);
        hopY = recoil * 9;
        angleZ = -10 * recoil + Math.sin(ae * 14) * 4 * (1 - Math.min(1, ae / 1.4));
        angleY = -6 * recoil;
        browL = 0.7;
        browR = 0.7;
        mouthForm = ae < 0.6 ? -0.55 : 0.75;
        mouthOpen = ae < 0.6 ? 0.55 : 0.22;
        armL = 0.52 * recoil;
        armR = 0.52 * recoil;
        elbowL = 0.6;
        elbowR = 0.6;
        cheek = 0.75;
        ahogeTarget = 1.1 * recoil;
        break;
      }
      case 'nod': {
        const n = Math.sin(ae * 8.5);
        angleY = -8 + n * 12;
        angleZ = 4;
        armR = 0.72;
        elbowR = 0.85;
        eyeSmile = 0.45;
        mouthForm = 0.82;
        mouthOpen = 0.22;
        cheek = 0.38;
        hopY = Math.max(0, n) * 3.5;
        break;
      }
      case 'jump': {
        const j = Math.abs(Math.sin(ae * 5.8));
        hopY = j * 21;
        armL = 0.8 + j * 0.55;
        armR = 0.8 + j * 0.55;
        elbowL = 0.35;
        elbowR = 0.35;
        legL = j * 0.42;
        legR = -j * 0.36;
        eyeSmile = 1;
        mouthForm = 1;
        mouthOpen = 0.48;
        cheek = 0.52;
        extraSkirtTarget = j * 0.85;
        ahogeTarget = j * 0.9;
        break;
      }
      case 'study': {
        notebook = 1;
        armL = 0.58;
        armR = 0.58;
        elbowL = 0.9;
        elbowR = 0.9;
        angleY = -9 + Math.sin(ae * 2.2) * 2.5;
        angleZ = Math.sin(ae * 1.6) * 3.5;
        ballX = Math.sin(ae * 2.8) * 0.65;
        ballY = 0.48;
        browL = -0.15;
        browR = -0.15;
        mouthForm = 0.15;
        mouthOpen = 0.12 + 0.12 * Math.max(0, Math.sin(ae * 6.5));
        break;
      }
      case 'shy': {
        angleZ = -11 + Math.sin(ae * 3.2) * 3;
        angleY = -5;
        ballX = 0.55;
        ballY = 0.2;
        browL = 0.55;
        browR = 0.55;
        cheek = 1.0;
        armL = 0.95;
        armR = 0.95;
        elbowL = 1.0;
        elbowR = 1.0;
        mouthForm = -0.18;
        mouthOpen = 0.14;
        bodyZ = -3;
        ahogeTarget = -0.55;
        break;
      }
      case 'cheer': {
        const c = Math.sin(ae * 9.5);
        armL = 1.15 + c * 0.3;
        armR = 1.15 - c * 0.3;
        elbowL = 0.3 + c * 0.25;
        elbowR = 0.3 - c * 0.25;
        hopY = Math.abs(c) * 10;
        bodyZ = c * 5.5;
        angleZ = c * 6;
        eyeSmile = 0.9;
        mouthForm = 1;
        mouthOpen = 0.52;
        cheek = 0.58;
        if (t - this.lastParticleSpawn > 0.45) {
          this.lastParticleSpawn = t;
          this.spawnParticle('note', 108, 48, Math.random() > 0.5 ? '#ec4899' : '#3b82f6');
        }
        break;
      }
      case 'sleepy': {
        const sway = Math.sin(ae * 1.9);
        eyeL = 0.24 + Math.max(0, sway) * 0.14;
        eyeR = 0.24 + Math.max(0, sway) * 0.14;
        angleY = -10 - Math.abs(sway) * 5;
        angleZ = sway * 9;
        bodyZ = sway * 3.5;
        mouthForm = -0.4;
        mouthOpen = ae > 0.7 && ae < 1.8 ? 0.58 : 0.08;
        browL = -0.35;
        browR = -0.35;
        cheek = 0.35;
        if (t - this.lastParticleSpawn > 0.85) {
          this.lastParticleSpawn = t;
          this.spawnParticle('zzz', 132, 42, '#60a5fa');
        }
        break;
      }
      case 'spin': {
        const sp = Math.min(1, ae / 1.15);
        spinPhase = sp;
        hopY = Math.sin(sp * Math.PI) * 12;
        armL = 0.72;
        armR = 0.72;
        elbowL = 0.15;
        elbowR = 0.15;
        eyeSmile = 0.85;
        mouthForm = 0.95;
        mouthOpen = 0.35;
        cheek = 0.55;
        extraSkirtTarget = 1.25 * Math.sin(sp * Math.PI);
        if (t - this.lastParticleSpawn > 0.24) {
          this.lastParticleSpawn = t;
          this.spawnParticle('sparkle', 108, 72, '#fbbf24');
        }
        break;
      }
      case 'starry': {
        eyeStar = 1;
        eyeL = 1;
        eyeR = 1;
        browL = 0.45;
        browR = 0.45;
        armL = 0.88;
        armR = 0.88;
        elbowL = 0.95;
        elbowR = 0.95;
        angleZ = Math.sin(ae * 3.5) * 5;
        hopY = Math.abs(Math.sin(ae * 4.5)) * 6;
        mouthForm = 0.95;
        mouthOpen = 0.34;
        cheek = 0.62;
        if (t - this.lastParticleSpawn > 0.38) {
          this.lastParticleSpawn = t;
          this.spawnParticle('star', 108, 44, '#fbbf24');
        }
        break;
      }
      case 'concert': {
        const beat = ae * 8.0;
        const s = Math.sin(beat);
        const c = Math.cos(beat);
        eyeStar = 0.95;
        eyeSmile = s > 0.4 ? 0.85 : 0;
        hopY = Math.abs(s) * 15;
        armL = 1.1 + s * 0.4;
        armR = 1.1 - s * 0.4;
        elbowL = 0.35 + c * 0.35;
        elbowR = 0.35 - c * 0.35;
        legL = s * 0.55;
        legR = -s * 0.55;
        bodyZ = s * 7.5;
        angleZ = -s * 7.5;
        mouthForm = 1;
        mouthOpen = 0.35 + Math.abs(c) * 0.35;
        cheek = 0.7;
        extraSkirtTarget = Math.abs(s) * 0.95;
        ahogeTarget = c * 0.9;
        if (t - this.lastParticleSpawn > 0.28) {
          this.lastParticleSpawn = t;
          const kinds: PetParticle['kind'][] = ['star', 'note', 'sparkle', 'heart'];
          const colors = ['#fbbf24', '#f472b6', '#38bdf8', '#a855f7'];
          const i = Math.floor(Math.random() * kinds.length);
          this.spawnParticle(kinds[i], 108, 46, colors[i]);
        }
        break;
      }
      case 'drag': {
        const kick = Math.sin(t * 14);
        hopY = 10 + Math.sin(t * 5) * 2;
        legL = kick * 0.68;
        legR = -kick * 0.68;
        armL = 0.95 + Math.sin(t * 10) * 0.2;
        armR = 0.95 - Math.sin(t * 10) * 0.2;
        elbowL = 0.4;
        elbowR = 0.4;
        angleZ = -this.dragImpulseX * 14;
        bodyZ = -this.dragImpulseX * 10;
        browL = 0.65;
        browR = 0.65;
        mouthForm = -0.5;
        mouthOpen = 0.45;
        cheek = 0.68;
        extraSkirtTarget = 0.55 + Math.abs(this.dragImpulseX) * 0.7;
        break;
      }
      case 'idle':
      default:
        break;
    }

    // Real-time lip-sync overlay when speaking dialogue
    if (this.speaking && this.action !== 'sleepy' && this.action !== 'drag') {
      const syllable =
        0.16 +
        0.38 * Math.max(0, Math.sin(t * 17.5)) * (0.55 + 0.45 * Math.sin(t * 7.3));
      mouthOpen = Math.max(mouthOpen, syllable);
    }

    // Smoothly interpolate Live2D parameters
    const smooth = 1 - Math.exp(-14 * dt);
    const p = this.params;
    p.ParamAngleX = lerp(p.ParamAngleX, angleX, smooth);
    p.ParamAngleY = lerp(p.ParamAngleY, angleY, smooth);
    p.ParamAngleZ = lerp(p.ParamAngleZ, angleZ, smooth);
    p.ParamEyeLOpen = lerp(p.ParamEyeLOpen, eyeL, 1 - Math.exp(-26 * dt));
    p.ParamEyeROpen = lerp(p.ParamEyeROpen, eyeR, 1 - Math.exp(-26 * dt));
    p.ParamEyeSmile = lerp(p.ParamEyeSmile, eyeSmile, smooth);
    p.ParamEyeStar = lerp(p.ParamEyeStar, eyeStar, smooth);
    p.ParamEyeBallX = lerp(p.ParamEyeBallX, ballX, smooth);
    p.ParamEyeBallY = lerp(p.ParamEyeBallY, ballY, smooth);
    p.ParamBrowLY = lerp(p.ParamBrowLY, browL, smooth);
    p.ParamBrowRY = lerp(p.ParamBrowRY, browR, smooth);
    p.ParamMouthOpenY = lerp(p.ParamMouthOpenY, mouthOpen, 1 - Math.exp(-24 * dt));
    p.ParamMouthForm = lerp(p.ParamMouthForm, mouthForm, smooth);
    p.ParamCheek = lerp(p.ParamCheek, cheek, smooth);
    p.ParamBodyAngleX = lerp(p.ParamBodyAngleX, bodyX, smooth);
    p.ParamBodyAngleZ = lerp(p.ParamBodyAngleZ, bodyZ, smooth);
    p.ParamBreath = breath;
    p.ParamArmL = lerp(p.ParamArmL, armL, smooth);
    p.ParamArmR = lerp(p.ParamArmR, armR, smooth);
    p.ParamElbowL = lerp(p.ParamElbowL, elbowL, smooth);
    p.ParamElbowR = lerp(p.ParamElbowR, elbowR, smooth);
    p.ParamLegL = lerp(p.ParamLegL, legL, smooth);
    p.ParamLegR = lerp(p.ParamLegR, legR, smooth);
    p.ParamHopY = lerp(p.ParamHopY, hopY, smooth);
    p.ParamSpinPhase = spinPhase;
    p.ParamNotebook = lerp(p.ParamNotebook, notebook, smooth);
    p.PhysFacing = lerp(p.PhysFacing, this.facingTarget, 1 - Math.exp(-16 * dt));

    // Step Live2D spring-damper physics chains
    const inertia = -this.dragImpulseX * 0.9 - p.ParamAngleZ * 0.026 - p.ParamBodyAngleZ * 0.03;
    const hopBounce = p.ParamHopY * 0.032;
    p.PhysHairFront = this.hairFrontSpring.step(inertia * 0.8 + Math.sin(t * 2.1) * 0.06, dt);
    p.PhysHairSideL = this.hairSideLSpring.step(
      inertia * 1.25 - hopBounce + Math.sin(t * 2.3 + 0.5) * 0.09,
      dt,
    );
    p.PhysHairSideR = this.hairSideRSpring.step(
      inertia * 1.25 + hopBounce + Math.sin(t * 2.3 - 0.5) * 0.09,
      dt,
    );
    p.PhysRibbon = this.ribbonSpring.step(inertia * 1.1 + Math.sin(t * 3.1) * 0.1 + hopBounce, dt);
    p.PhysSkirt = this.skirtSpring.step(inertia * 0.75 + extraSkirtTarget, dt);
    p.ParamAhogeBounce = this.ahogeSpring.step(ahogeTarget + inertia * 0.6, dt);

    // Decay drag velocity smoothly
    this.dragImpulseX *= Math.exp(-10 * dt);

    // Update ambient particles
    for (let i = this.particles.length - 1; i >= 0; i--) {
      const pt = this.particles[i];
      pt.life += dt;
      pt.x += pt.vx * dt;
      pt.y += pt.vy * dt;
      pt.vy += 8 * dt;
      if (pt.life >= pt.maxLife) {
        this.particles.splice(i, 1);
      }
    }
  }
}
