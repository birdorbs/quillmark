# document :: Kepler's Third Law, From the Planets to the Moons of Jupiter

~~~yaml
$quill: ieee_paper
authors:
  - name: Dolores Sitamet
    department: Department of Physics
    organization: University of Birdorbs
index_terms: [Orbits, Planets, Moons]
bibliography: |-
  @book{kepler1619,
    title={Harmonices Mundi},
    author={Kepler, Johannes},
    year=1619
  }
  @book{newton1687,
    title={Philosophiae Naturalis Principia Mathematica},
    author={Newton, Isaac},
    year=1687
  }
  @book{galilei1610,
    title={Sidereus Nuncius},
    author={Galilei, Galileo},
    year=1610
  }
~~~

We compare the distances and periods of five planets and four moons, and find that each family keeps Kepler's third law to within 0.2%.

# section :: Introduction

The farther a planet is from the Sun, the longer its year. Kepler found the exact rule in 1619 [@kepler1619], and @{newton1687} showed that it follows from gravity. This note checks the rule against five planets, and then against the four moons that Galileo saw circling Jupiter [@galilei1610].

# section :: The law

With the period $T$ in years and the distance $a$ in astronomical units, the third law reads

$$\frac{T^2}{a^3} = 1$$ {#eq:law}

The same constant holds for **every** body that circles the Sun, from a comet to a gas giant.

# section :: Five planets

| Planet | $a$ | $T$ | $T^2/a^3$ |
| :--- | ---: | ---: | ---: |
| Mercury | 0.387 | 0.241 | 1.002 |
| Venus | 0.723 | 0.615 | 1.001 |
| Earth | 1.000 | 1.000 | 1.000 |
| Mars | 1.524 | 1.881 | 1.000 |
| Jupiter | 5.203 | 11.862 | 0.999 |

: Distance and period of five planets {#tbl:planets}

The last column of @tbl:planets stays within 0.2% of the value in @eq:law, over a range of distances of more than thirteen to one.

# section :: Why it holds

A planet on a circular orbit is held there by the pull of the Sun, whose mass is $M$. Setting that pull equal to the force the circle needs gives

$$\frac{G M}{a^2} = \frac{4 \pi^2 a}{T^2}$$ {#eq:balance}

and collecting $T$ and $a$ on one side leaves

$$\frac{T^2}{a^3} = \frac{4 \pi^2}{G M}$$ {#eq:newton}

The planet's own mass has dropped out. Only the mass at the centre is left, so every family of orbits has a constant of its own.

# section :: Four moons of Jupiter

Around Jupiter, $M$ in @eq:newton is the mass of Jupiter. We divide by the value for Io, so that the first row reads one.

| Moon | $a$ (1000 km) | $T$ (days) | Ratio |
| :--- | ---: | ---: | ---: |
| Io | 421.8 | 1.769 | 1.000 |
| Europa | 671.1 | 3.551 | 1.000 |
| Ganymede | 1070.4 | 7.155 | 1.001 |
| Callisto | 1882.7 | 16.689 | 1.001 |

: Distance and period of the Galilean moons {#tbl:moons}

@tbl:moons shows the same agreement as @tbl:planets, around a centre about a thousand times lighter than the Sun.

# section :: Conclusion

One rule, read from the planets, also describes moons that Kepler's data did not hold. The constant changes with the body at the centre, as @eq:law and @eq:newton require.
