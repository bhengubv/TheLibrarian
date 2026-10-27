# On-device compilation

## The manufacturing thesis

Software today is manufactured centrally and shipped. One binary is produced for
a generic target and sent to thousands of different devices, which means it is
built for the lowest common denominator. Every device ends up running code
optimised for no device in particular.

3D printing does not work that way. You hold the design and fabricate locally,
on demand, to fit.

Applied to compilation: hold the design, compile on the device, for *that*
device — its real capabilities after the audit, its actual core and thread
topology, its actual cache sizes, its actual thermal envelope. The binary fits
the machine the way a printed part fits the thing it is for.

This is not development on a phone in the traditional sense. Nobody is editing
code on a handset. It is manufacturing at the point of use.

## Your phone is already a compiler

This is the part that settles the feasibility argument.

Every Android phone already compiles code on-device. It does it at install time,
and again in the background while the device is idle and charging, using profiles
of how the owner actually uses the application. The hardware does this routinely,
on battery, without anyone noticing.

So the capability is present and proven. It is simply locked to one language,
hidden from everyone, and it throws away everything it learns between runs.

Same pattern as the firmware caps: present in the hardware, gated by convention
rather than by physics.

## Why this is the same project

On-device compilation sounds absurd if you picture fifty thousand build steps on
a handset. It stops being absurd once the rest of TheLibrarian exists.

With a Catalogue that remembers and recognises work by identity, the device never
does the bulk work. It compiles the handful of things that genuinely differ for
*this* machine and takes everything else from the shelf. The heavy work was done
once, somewhere, by someone, and is recognised rather than repeated.

The two ideas need each other:

- Rebuild-by-identity is what makes on-device compilation sane.
- On-device compilation is what makes rebuild-by-identity worth having.

Neither is a side quest for the other.

## What the device contributes that a build farm cannot

- **Its own Description.** The real machine, measured, including whatever the
  Assessments module unlocked. A central builder can only ever guess.
- **Its own thermal envelope.** The schedule that is right for a cooled rack is
  wrong for a phone in a pocket, and vice versa.
- **Its own usage.** Profiles of how this owner actually uses the software, which
  is information that exists nowhere else and cannot be shipped in.

## Known constraints

Stated plainly, because the thesis is strong enough not to need them hidden.

- **Thermals, not compute, are the limit.** A modern handset SoC has the cores
  and the memory of a workstation from a decade ago. What it does not have is
  sustained cooling. Compilation must be schedulable in bursts and resumable.
- **Storage and wear.** A persistent catalogue on flash has a size budget and a
  write budget. Both are real and both are measurable.
- **Energy.** The existing on-device compilation runs while idle and charging for
  a reason, and that constraint is inherited.
- **Not every device should compile everything.** A device with a cold catalogue
  and no peers has nothing to recognise and will do the full work. The identity
  scheme is what makes a shared shelf possible later; that is why identity comes
  first and distribution comes after.

## Relationship to the wider device thesis

A software-defined device on cheap hardware only holds up if the software fits
the machine it lands on. Shipping one generic binary to every device contradicts
that at the root. On-device compilation is the same move as fitting the software
to the machine, applied one level up — and it is the layer at which "build once,
target many" becomes true rather than aspirational.
